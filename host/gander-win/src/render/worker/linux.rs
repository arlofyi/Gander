// SPDX-License-Identifier: Apache-2.0
//! Linux: launching one `gander-render` job in a contained process (ADR-0009 #11).
//!
//! The Windows job object becomes, for every job:
//!
//! 1. The file the resolver opened is passed as a **read-only** descriptor: duplicated when it is
//!    already `O_RDONLY`, else (an `O_PATH` or read-write descriptor) reopened read-only through
//!    `/proc/self/fd`. It must be a regular file. In the worker it is fd [`WORKER_FD`] (3) and
//!    the job says so in `handle`; the worker never receives a path.
//! 2. The worker gets a clean environment (`PATH`, `HOME`, the XDG cache and runtime folders,
//!    `TMPDIR`, `LC_ALL=C`, `MALLOC_ARENA_MAX=2`) and its own **process group**.
//! 3. Between `fork` and `exec` (`pre_exec`): `PR_SET_PDEATHSIG(SIGKILL)` (the worker dies with
//!    the host thread that started it; the spawn is refused if the host is already gone),
//!    `PR_SET_NO_NEW_PRIVS`, nice 10 (below normal), and `setrlimit`: `RLIMIT_DATA` = the memory
//!    cap (512 MiB), `RLIMIT_AS` = [`ADDRESS_SPACE_FACTOR`] times it as a backstop,
//!    `RLIMIT_CPU` = the CPU cap (20 s, `SIGXCPU`, then `SIGKILL` one second later),
//!    `RLIMIT_NOFILE` = [`MAX_OPEN_FILES`], `RLIMIT_FSIZE` = [`MAX_FILE_SIZE`], `RLIMIT_CORE` = 0.
//!    Every descriptor above 3 is marked close-on-exec (`close_range`), so nothing else the host
//!    holds reaches the worker. The limits are inherited by the converters the worker starts
//!    (`pdftoppm`, GStreamer); unlike the Windows worker it may start children, because those
//!    converters are how Linux renders PDF and video (the Windows job allows one process).
//! 4. stdout is drained into a capped buffer, stderr into a short capped diagnostic string. The
//!    host polls every 25 ms: past the wall-clock timeout, or once the worker's CPU time (from
//!    `/proc/<pid>/stat`; `RLIMIT_CPU` only counts whole seconds) reaches the cap, it stops
//!    waiting and reports a timeout. Whatever happened,
//!    the **whole process group is killed** (`SIGKILL`) while the worker's pid is still reserved
//!    (it is a zombie or alive: `waitid(WNOWAIT)`), so no converter outlives its job and a
//!    recycled pid can never be hit; then the worker is reaped with `wait4` for its CPU time and
//!    peak memory.
//!
//! What has no Linux equivalent here: the low-integrity token and the UI restrictions (the
//! worker has the user's file access; the descriptors and the caps are the containment).

use std::ffi::CString;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::drain;
use super::{WorkerConfig, WorkerLimits, WorkerOutcome, WorkerReport};
use crate::render::job::RenderJob;

/// The descriptor number the file has inside the worker (`RenderJob::handle`).
pub const WORKER_FD: RawFd = 3;

/// How often the host checks a running worker.
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// `RLIMIT_AS` is this many times the memory cap. `RLIMIT_DATA` is the real cap (it counts
/// private writable memory, as the Windows job counts committed memory); the address space also
/// holds reserved-but-unused regions (thread stacks, malloc arenas, the converters' shared
/// libraries), so a cap of the same size would refuse work that uses far less memory.
pub const ADDRESS_SPACE_FACTOR: usize = 4;

/// `RLIMIT_NOFILE` of the worker and its converters.
pub const MAX_OPEN_FILES: u64 = 256;

/// `RLIMIT_FSIZE`: the worker writes no files; its converters may refresh a small cache (the
/// GStreamer registry).
pub const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;

/// Nice value of the worker (below normal priority).
const WORKER_NICE: libc::c_int = 10;

/// Lowest descriptor number the host-side copy of the file gets, so that it never collides with
/// stdio or [`WORKER_FD`] in the child.
const SOURCE_FD_MIN: RawFd = 10;

/// `CLOSE_RANGE_CLOEXEC` (Linux 5.11).
const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;

/// The caps as `setrlimit` values (computed before `fork`: nothing is allocated after it).
#[derive(Debug, Clone, Copy)]
struct Rlimits {
    data: u64,
    address_space: u64,
    cpu_soft: u64,
    cpu_hard: u64,
}

impl Rlimits {
    fn new(limits: &WorkerLimits) -> Self {
        let data = limits.memory_bytes as u64;
        let cpu = limits.cpu_time.as_secs_f64().ceil().max(1.0) as u64;
        Self {
            data,
            address_space: data.saturating_mul(ADDRESS_SPACE_FACTOR as u64),
            cpu_soft: cpu,
            cpu_hard: cpu + 1,
        }
    }
}

/// Runs one job in a fresh worker and waits for it.
///
/// `file` must be an open regular file; the worker gets a read-only copy and the caller's
/// descriptor is not modified. `job.handle` is overwritten with [`WORKER_FD`].
pub fn run_job(config: &WorkerConfig, file: &File, job: &RenderJob) -> io::Result<WorkerReport> {
    let limits = config.limits;
    let started = Instant::now();

    let source = read_only_copy(file)?;
    let mut job = job.clone();
    job.handle = WORKER_FD as u64;
    let body = serde_json::to_vec(&job).map_err(io::Error::other)?;

    let parent = std::process::id();
    let source_fd = source.as_raw_fd();
    let rlimits = Rlimits::new(&limits);
    let mut cmd = Command::new(&config.exe);
    cmd.env_clear()
        .envs(worker_env())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    if let Some(dir) = config.exe.parent() {
        cmd.current_dir(dir);
    }
    // SAFETY: `child_setup` only makes async-signal-safe system calls on values computed before
    // the fork; it allocates nothing and takes no locks.
    unsafe {
        cmd.pre_exec(move || child_setup(source_fd, parent, rlimits));
    }
    let mut child = cmd.spawn()?;
    drop(source);
    let pid = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;

    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        kill_group(pid);
        let _ = reap(pid);
        return Err(io::Error::other("worker pipes missing"));
    };
    let out_cap = limits.max_output_bytes;
    let out_reader = thread::spawn(move || drain(stdout, out_cap));
    let err_reader = thread::spawn(move || drain(stderr, 8 * 1024));
    // A worker that dies before reading its stdin makes this fail; the exit status says why.
    let _ = stdin.write_all(&body);
    drop(stdin);

    let deadline = started + limits.wall_timeout;
    let mut killed_by_host = false;
    let mut cpu_killed = false;
    loop {
        match exited(pid) {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => {
                kill_group(pid);
                let _ = reap(pid);
                return Err(e);
            }
        }
        let now = Instant::now();
        if now >= deadline {
            killed_by_host = true;
            break;
        }
        // RLIMIT_CPU counts whole seconds; the host enforces a finer cap itself, as on Windows.
        if process_cpu_time(pid).is_some_and(|t| t >= limits.cpu_time) {
            cpu_killed = true;
            break;
        }
        thread::sleep((deadline - now).min(POLL_INTERVAL));
    }
    // The pid is still ours (alive or a zombie): end every process of the job's group.
    kill_group(pid);
    let (status, usage) = reap(pid)?;

    let (stdout_bytes, overflow) = out_reader
        .join()
        .map_err(|_| io::Error::other("stdout reader panicked"))?;
    let (stderr_bytes, _) = err_reader
        .join()
        .map_err(|_| io::Error::other("stderr reader panicked"))?;

    let user_time = timeval(usage.ru_utime);
    let cpu_used = user_time + timeval(usage.ru_stime);
    let (exit_code, signal) = if libc::WIFEXITED(status) {
        (libc::WEXITSTATUS(status) as u32, None)
    } else if libc::WIFSIGNALED(status) {
        let sig = libc::WTERMSIG(status);
        (128 + sig as u32, Some(sig))
    } else {
        (u32::MAX, None)
    };
    let cpu_cap_hit = cpu_killed
        || signal == Some(libc::SIGXCPU)
        || (signal == Some(libc::SIGKILL)
            && cpu_used + Duration::from_millis(50) >= limits.cpu_time);
    let outcome = WorkerOutcome::from_exit(
        exit_code,
        killed_by_host || cpu_killed,
        cpu_cap_hit,
        stdout_bytes,
        overflow,
    );
    Ok(WorkerReport {
        outcome,
        exit_code,
        peak_memory_bytes: usize::try_from(usage.ru_maxrss)
            .unwrap_or(0)
            .saturating_mul(1024),
        user_time,
        elapsed: started.elapsed(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
    })
}

/// The worker's environment: only what the renderers and their converters need.
fn worker_env() -> Vec<(String, String)> {
    let mut env = Vec::new();
    let path = std::env::var("PATH")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".to_owned());
    env.push(("PATH".to_owned(), path));
    for var in ["HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "TMPDIR"] {
        if let Ok(v) = std::env::var(var)
            && !v.is_empty()
        {
            env.push((var.to_owned(), v));
        }
    }
    // Plain number formats for the converters' output, and few malloc arenas so the address
    // space backstop is not spent on reservations.
    env.push(("LC_ALL".to_owned(), "C".to_owned()));
    env.push(("MALLOC_ARENA_MAX".to_owned(), "2".to_owned()));
    env
}

/// Runs in the child between `fork` and `exec`. Async-signal-safe calls only.
fn child_setup(source: RawFd, parent: u32, rl: Rlimits) -> io::Result<()> {
    // SAFETY: plain system calls with valid arguments; nothing here allocates.
    unsafe {
        if libc::prctl(
            libc::PR_SET_PDEATHSIG,
            libc::SIGKILL as libc::c_ulong,
            0,
            0,
            0,
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        // The host may have died between fork and prctl: then nobody would kill us.
        if libc::getppid() as u32 != parent {
            return Err(io::Error::from_raw_os_error(libc::ESRCH));
        }
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return Err(io::Error::last_os_error());
        }
        // Best effort, as on Windows (the priority class is a request).
        libc::setpriority(libc::PRIO_PROCESS, 0, WORKER_NICE);
        set_limit(libc::RLIMIT_DATA, rl.data, rl.data)?;
        set_limit(libc::RLIMIT_AS, rl.address_space, rl.address_space)?;
        set_limit(libc::RLIMIT_CPU, rl.cpu_soft, rl.cpu_hard)?;
        set_limit(libc::RLIMIT_NOFILE, MAX_OPEN_FILES, MAX_OPEN_FILES)?;
        set_limit(libc::RLIMIT_FSIZE, MAX_FILE_SIZE, MAX_FILE_SIZE)?;
        set_limit(libc::RLIMIT_CORE, 0, 0)?;
        // The file at fd 3 (dup2 clears close-on-exec on the new descriptor).
        if libc::dup2(source, WORKER_FD) < 0 {
            return Err(io::Error::last_os_error());
        }
        // Nothing else the host holds may cross `exec`.
        let marked = libc::syscall(
            libc::SYS_close_range,
            (WORKER_FD + 1) as libc::c_uint,
            libc::c_uint::MAX,
            CLOSE_RANGE_CLOEXEC,
        );
        if marked != 0 {
            // Kernel without close_range: mark every descriptor up to the new limit.
            for fd in (WORKER_FD + 1)..(MAX_OPEN_FILES as RawFd).max(1024) {
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            }
        }
    }
    Ok(())
}

/// `setrlimit`, never raising a limit the host already has lower.
///
/// # Safety
/// Async-signal-safe; called between `fork` and `exec`.
unsafe fn set_limit(resource: libc::__rlimit_resource_t, soft: u64, hard: u64) -> io::Result<()> {
    let mut current = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: valid out-pointer.
    if unsafe { libc::getrlimit(resource, &mut current) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let hard = hard.min(current.rlim_max);
    let new = libc::rlimit {
        rlim_cur: soft.min(hard),
        rlim_max: hard,
    };
    // SAFETY: valid pointer to an initialised struct.
    if unsafe { libc::setrlimit(resource, &new) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A close-on-exec, read-only descriptor of the same regular file, numbered at least
/// [`SOURCE_FD_MIN`].
fn read_only_copy(file: &File) -> io::Result<OwnedFd> {
    let fd = file.as_raw_fd();
    // SAFETY: plain fcntl/fstat on a descriptor the caller owns; results are checked.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: zeroed stat is a valid out-parameter.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: valid descriptor and out-pointer (fstat works on O_PATH descriptors too).
    if unsafe { libc::fstat(fd, &mut st) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if st.st_mode & libc::S_IFMT != libc::S_IFREG {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the render worker only reads regular files",
        ));
    }
    let read_only = flags & libc::O_PATH == 0 && flags & libc::O_ACCMODE == libc::O_RDONLY;
    let raw = if read_only {
        // SAFETY: duplicates a valid descriptor.
        unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, SOURCE_FD_MIN) }
    } else {
        // The magic link reopens the very inode the resolver opened (never a path lookup of
        // the shared folder), with read access only.
        let link =
            CString::new(format!("/proc/self/fd/{fd}").as_bytes()).map_err(io::Error::other)?;
        // SAFETY: NUL-terminated path; the result is checked.
        let reopened = unsafe {
            libc::open(
                link.as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOCTTY,
            )
        };
        if reopened < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `reopened` is a fresh descriptor owned here.
        let reopened = unsafe { OwnedFd::from_raw_fd(reopened) };
        // SAFETY: duplicates a valid descriptor.
        unsafe { libc::fcntl(reopened.as_raw_fd(), libc::F_DUPFD_CLOEXEC, SOURCE_FD_MIN) }
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a fresh descriptor owned by nobody else.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

/// Whether `pid` has exited, without reaping it (its pid stays reserved).
fn exited(pid: libc::pid_t) -> io::Result<bool> {
    // SAFETY: zeroed siginfo is a valid out-parameter; WNOWAIT leaves the child waitable.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let r = libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        );
        if r != 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(e);
        }
        Ok(info.si_pid() != 0)
    }
}

/// Kills every process in the job's group (the worker and its converters).
fn kill_group(pid: libc::pid_t) {
    // SAFETY: plain kill; the group id is the worker's pid, which is not reaped yet.
    unsafe { libc::kill(-pid, libc::SIGKILL) };
}

/// Reaps `pid`; its wait status and resource usage.
fn reap(pid: libc::pid_t) -> io::Result<(libc::c_int, libc::rusage)> {
    let mut status = 0;
    // SAFETY: zeroed rusage is a valid out-parameter.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: valid out-pointers.
        let r = unsafe { libc::wait4(pid, &mut status, 0, &mut usage) };
        if r == pid {
            return Ok((status, usage));
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// User plus system CPU time of a running (or zombie) process, from `/proc/<pid>/stat`.
fn process_cpu_time(pid: libc::pid_t) -> Option<Duration> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    cpu_time_from_stat(&stat, clock_ticks())
}

/// Clock ticks per second (`sysconf(_SC_CLK_TCK)`).
fn clock_ticks() -> u64 {
    // SAFETY: plain sysconf query.
    let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    u64::try_from(t).ok().filter(|&t| t > 0).unwrap_or(100)
}

/// `utime + stime` (fields 14 and 15) of a `/proc/<pid>/stat` line. The command name (field 2)
/// may contain spaces and parentheses, so fields are counted after its last `)`.
fn cpu_time_from_stat(stat: &str, ticks_per_sec: u64) -> Option<Duration> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let mut fields = rest.split_whitespace();
    // `rest` starts at field 3 (state); utime is field 14.
    let utime: u64 = fields.nth(11)?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    let ticks = utime + stime;
    Some(Duration::from_millis(
        ticks.saturating_mul(1000) / ticks_per_sec.max(1),
    ))
}

fn timeval(t: libc::timeval) -> Duration {
    Duration::from_secs(u64::try_from(t.tv_sec).unwrap_or(0))
        + Duration::from_micros(u64::try_from(t.tv_usec).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;

    fn temp_file(name: &str, body: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("gander-wl-{name}-{}", std::process::id()));
        std::fs::write(&p, body).unwrap();
        p
    }

    fn access_mode(fd: &OwnedFd) -> libc::c_int {
        // SAFETY: valid descriptor.
        unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFL) & (libc::O_ACCMODE | libc::O_PATH) }
    }

    #[test]
    fn read_write_and_path_descriptors_are_reopened_read_only() {
        let p = temp_file("rw", b"resolver handle");
        let rw = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&p)
            .unwrap();
        let copy = read_only_copy(&rw).unwrap();
        assert_eq!(access_mode(&copy), libc::O_RDONLY);
        assert!(copy.as_raw_fd() >= SOURCE_FD_MIN);
        let mut f = File::from(copy);
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        assert_eq!(s, "resolver handle");

        let path_fd = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH)
            .open(&p)
            .unwrap();
        let mut f = File::from(read_only_copy(&path_fd).unwrap());
        f.seek(SeekFrom::Start(9)).unwrap();
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        assert_eq!(s, "handle");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn only_regular_files_are_passed() {
        let dir = File::open(std::env::temp_dir()).unwrap();
        assert_eq!(
            read_only_copy(&dir).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn cpu_time_is_read_from_proc_stat() {
        let stat = "4242 (a (weird) name) R 1 2 3 4 5 6 7 8 9 10 150 50 0 0 20 0 1 0";
        assert_eq!(
            cpu_time_from_stat(stat, 100),
            Some(Duration::from_millis(2000))
        );
        assert_eq!(cpu_time_from_stat("garbage", 100), None);
        // SAFETY: getpid has no preconditions.
        let me = unsafe { libc::getpid() };
        assert!(process_cpu_time(me).is_some());
    }

    #[test]
    fn rlimits_follow_the_worker_limits() {
        let rl = Rlimits::new(&WorkerLimits::default());
        assert_eq!(rl.data, 512 * 1024 * 1024);
        assert_eq!(rl.address_space, 4 * 512 * 1024 * 1024);
        assert_eq!((rl.cpu_soft, rl.cpu_hard), (20, 21));
    }

    #[test]
    fn the_environment_is_an_allowlist() {
        let env = worker_env();
        assert!(env.iter().all(|(k, _)| {
            [
                "PATH",
                "HOME",
                "XDG_CACHE_HOME",
                "XDG_RUNTIME_DIR",
                "TMPDIR",
                "LC_ALL",
                "MALLOC_ARENA_MAX",
            ]
            .contains(&k.as_str())
        }));
        assert!(env.iter().any(|(k, _)| k == "PATH"));
    }

    /// The containment itself, with `/bin/sh` standing in for the worker: fd 3 is the file and
    /// read-only, no other host descriptor is open, the limits and the process group are set,
    /// and a child left behind is killed with the group.
    #[test]
    fn a_stand_in_worker_sees_only_its_file_and_its_limits() {
        let p = temp_file("payload", b"payload");
        let file = File::open(&p).unwrap();
        // A host descriptor that must not leak (opened without close-on-exec on purpose).
        // SAFETY: plain open of an existing file.
        let leak = unsafe {
            libc::open(
                CString::new(p.as_os_str().as_bytes()).unwrap().as_ptr(),
                libc::O_RDONLY,
            )
        };
        assert!(leak >= 0);
        let script = format!(
            "read job; cat <&3; echo; ls /proc/self/fd | tr '\\n' ' '; echo; \
             ulimit -v; ulimit -t; ulimit -n; ulimit -f; \
             test \"$(ps -o pgid= -p $$ | tr -d ' ')\" = \"$$\" && echo own-group; \
             grep NoNewPrivs /proc/self/status | tr -d '\\t'; \
             (sleep 30 & echo $! > {dir}/gander-wl-orphan-{pid}); exit 2",
            dir = std::env::temp_dir().display(),
            pid = std::process::id()
        );
        let sh = std::env::temp_dir().join(format!("gander-wl-sh-{}", std::process::id()));
        std::fs::write(&sh, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&sh, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let config = WorkerConfig::new(&sh);
        let job = RenderJob::thumb(crate::render::job::RenderKind::Image, "png", 128);
        let report = run_job(&config, &file, &job).unwrap();
        // SAFETY: closing our own descriptor.
        unsafe { libc::close(leak) };
        assert_eq!(report.exit_code, 2, "{report:?}");
        assert_eq!(report.outcome, WorkerOutcome::Unsupported);

        // The stand-in's stdout is gone with the outcome; rerun capturing it via exit 0.
        std::fs::write(
            &sh,
            format!("#!/bin/sh\n{}\n", script.replace("exit 2", "exit 0")),
        )
        .unwrap();
        // A duplicated descriptor shares its offset with the host's (as a duplicated Windows
        // handle does): the first run read to the end, and the worker always seeks to 0 itself.
        let report = run_job(&config, &File::open(&p).unwrap(), &job).unwrap();
        let WorkerOutcome::Ok(out) = report.outcome else {
            panic!("{report:?}");
        };
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "payload", "{out}");
        let mut fds: Vec<&str> = lines[1].split_whitespace().collect();
        fds.sort_unstable();
        // 0-2 stdio, 3 the file, and the descriptor `ls` itself opened for /proc/self/fd.
        assert_eq!(fds.len(), 5, "only stdio, the file and ls's own: {out}");
        assert_eq!(lines[2], (4 * 512 * 1024).to_string(), "{out}");
        assert_eq!(lines[3], "20", "{out}");
        assert_eq!(lines[4], MAX_OPEN_FILES.to_string(), "{out}");
        // dash reports `ulimit -f` in 512-byte blocks.
        assert_eq!(lines[5], (MAX_FILE_SIZE / 512).to_string(), "{out}");
        assert_eq!(lines[6], "own-group", "{out}");
        assert_eq!(lines[7], "NoNewPrivs:1", "{out}");

        // The orphaned `sleep` was killed with the group.
        let pidfile = std::env::temp_dir().join(format!("gander-wl-orphan-{}", std::process::id()));
        let orphan: i32 = std::fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        thread::sleep(Duration::from_millis(100));
        // SAFETY: signal 0 only probes.
        let alive = unsafe { libc::kill(orphan, 0) } == 0
            && std::fs::read_to_string(format!("/proc/{orphan}/stat"))
                .is_ok_and(|s| !s.contains(") Z "));
        assert!(!alive, "the group's children are killed after the job");
        for f in [&p, &sh, &pidfile] {
            let _ = std::fs::remove_file(f);
        }
    }

    #[test]
    fn the_wall_clock_kills_a_hung_worker_and_its_group() {
        let p = temp_file("hang", b"x");
        let sh = std::env::temp_dir().join(format!("gander-wl-hang-{}", std::process::id()));
        std::fs::write(&sh, "#!/bin/sh\nsleep 30 & sleep 30\n").unwrap();
        std::fs::set_permissions(&sh, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let mut config = WorkerConfig::new(&sh);
        config.limits.wall_timeout = Duration::from_millis(300);
        let job = RenderJob::thumb(crate::render::job::RenderKind::Image, "png", 128);
        let report = run_job(&config, &File::open(&p).unwrap(), &job).unwrap();
        assert_eq!(report.outcome, WorkerOutcome::TimedOut);
        assert_eq!(report.exit_code, 128 + libc::SIGKILL as u32);
        // The pipes closed, so the background sleep is gone too (else the drains would hang).
        assert!(report.elapsed < Duration::from_secs(5), "{report:?}");
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&sh);
    }

    #[test]
    fn a_missing_worker_is_a_spawn_error() {
        let p = temp_file("missing", b"x");
        let config = WorkerConfig::new("/nonexistent/gander-render");
        let job = RenderJob::thumb(crate::render::job::RenderKind::Image, "png", 128);
        assert!(run_job(&config, &File::open(&p).unwrap(), &job).is_err());
        let _ = std::fs::remove_file(&p);
    }
}
