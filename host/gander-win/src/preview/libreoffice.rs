// SPDX-License-Identifier: Apache-2.0
//! LibreOffice as the Office renderer when Microsoft Office is absent (always, on Linux):
//! `soffice --headless --convert-to pdf`, then the PDF pages go through the normal PDF renderer.
//!
//! The conversion runs here, in the host, because the Windows render worker may not start child
//! processes. It is contained the same way as far as it can be: the document is a private copy
//! in a scratch folder, LibreOffice gets a throw-away user profile (nothing is read from or
//! written to the owner's profile), it runs at below-normal priority without a window, and the
//! whole process tree is killed when the conversion ends or times out:
//!
//! - Windows: a job object that kills the tree on close, with a 2 GiB memory cap on the job.
//! - Linux (ADR-0009 #11): its own process group, killed with `SIGKILL` and waited for until no
//!   member is left; `PR_SET_PDEATHSIG`, `PR_SET_NO_NEW_PRIVS`, nice 10, `RLIMIT_DATA` 2 GiB per
//!   process, no core files, no inherited descriptors, and an environment without the display,
//!   the session bus or anything else of the host's (`SAL_USE_VCLPLUGIN=svp`). Any process still
//!   carrying the private profile's URL on its command line afterwards is killed too.
//!
//! Measured with LibreOffice 26.2 on Ubuntu 26.04 (Linux tests run the real `soffice`); on
//! Windows the tests drive this code with a stand-in `soffice` script.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::runner::JobResult;

#[cfg(target_os = "linux")]
use linux::KillOnClose;
#[cfg(windows)]
use windows::KillOnClose;

/// Largest document copied for conversion.
const MAX_DOC_BYTES: u64 = 256 * 1024 * 1024;
/// Largest PDF accepted back.
const MAX_PDF_BYTES: u64 = 64 * 1024 * 1024;
/// Memory cap: the whole LibreOffice process tree (Windows job), each process (Linux).
const JOB_MEMORY_BYTES: usize = 2 * 1024 * 1024 * 1024;
/// How long a kill waits for the job's processes to be gone.
const JOB_EXIT_WAIT: Duration = Duration::from_secs(5);

#[cfg(windows)]
mod windows {
    use std::io;
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
        JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
        TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

    use super::{JOB_EXIT_WAIT, JOB_MEMORY_BYTES};

    /// A job object that kills everything in it when closed.
    pub struct KillOnClose(HANDLE);

    impl KillOnClose {
        pub fn new() -> io::Result<Self> {
            // SAFETY: null attributes and name are allowed.
            let h = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = KillOnClose(h);
            // SAFETY: all-zero is a valid JOBOBJECT_EXTENDED_LIMIT_INFORMATION; the call gets a
            // correctly sized struct of the class's type.
            unsafe {
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                info.BasicLimitInformation.LimitFlags =
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
                info.JobMemoryLimit = JOB_MEMORY_BYTES;
                if SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(job)
        }

        /// Starts `cmd` (no window, below normal priority) and puts it in the job.
        pub fn spawn(&self, cmd: &mut Command, _profile_marker: &str) -> io::Result<Child> {
            let mut child = cmd
                .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
                .spawn()?;
            if let Err(e) = self.assign(&child) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
            Ok(child)
        }

        fn assign(&self, child: &Child) -> io::Result<()> {
            // SAFETY: both handles are valid while `child` is alive.
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// Terminates every process in the job and waits (bounded) until they have exited.
        /// `TerminateJobObject` only starts the termination: a process that is still dying keeps
        /// its working directory and open files in the scratch folder, and removing the folder
        /// right after would fail (measured 2026-11-02 under parallel test load: the folder leaked).
        pub fn kill(&self) {
            // SAFETY: valid job handle.
            unsafe { TerminateJobObject(self.0, 1) };
            let deadline = Instant::now() + JOB_EXIT_WAIT;
            while self.active_processes() > 0 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// Processes still running in the job (0 when it cannot be queried).
        fn active_processes(&self) -> u32 {
            // SAFETY: all-zero is a valid accounting struct; the call gets its exact size.
            unsafe {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
                if QueryInformationJobObject(
                    self.0,
                    JobObjectBasicAccountingInformation,
                    (&raw mut info).cast(),
                    size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    ptr::null_mut(),
                ) == 0
                {
                    return 0;
                }
                info.ActiveProcesses
            }
        }
    }

    impl Drop for KillOnClose {
        fn drop(&mut self) {
            // Every exit path (early return, `?`) ends here: kill and wait so the scratch folder,
            // dropped after this, is no longer in use.
            self.kill();
            // SAFETY: the handle came from CreateJobObjectW and is closed once; closing it kills any
            // process still in the job.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::{JOB_EXIT_WAIT, JOB_MEMORY_BYTES};
    use crate::preview::procs;

    /// `CLOSE_RANGE_CLOEXEC` (Linux 5.11).
    const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;

    /// LibreOffice's process group: everything in it is killed when the conversion ends.
    pub struct KillOnClose {
        /// Group id (the first process's pid) once started.
        group: Mutex<Option<u32>>,
        /// When the conversion started (clock ticks since boot).
        since: u64,
        /// The private profile's URL: only this conversion's processes carry it.
        marker: Mutex<String>,
    }

    impl KillOnClose {
        pub fn new() -> io::Result<Self> {
            Ok(Self {
                group: Mutex::new(None),
                since: procs::now_filetime(),
                marker: Mutex::new(String::new()),
            })
        }

        /// Starts `cmd` in its own process group, contained (see the module docs).
        pub fn spawn(&self, cmd: &mut Command, profile_marker: &str) -> io::Result<Child> {
            let parent = std::process::id();
            let data = JOB_MEMORY_BYTES as u64;
            cmd.env_clear().envs(environment()).process_group(0);
            // SAFETY: only async-signal-safe system calls between fork and exec.
            unsafe {
                cmd.pre_exec(move || {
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
                    if libc::getppid() as u32 != parent {
                        return Err(io::Error::from_raw_os_error(libc::ESRCH));
                    }
                    if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    libc::setpriority(libc::PRIO_PROCESS, 0, 10);
                    let mut cur = libc::rlimit {
                        rlim_cur: 0,
                        rlim_max: 0,
                    };
                    if libc::getrlimit(libc::RLIMIT_DATA, &mut cur) == 0 {
                        let hard = data.min(cur.rlim_max);
                        let lim = libc::rlimit {
                            rlim_cur: hard,
                            rlim_max: hard,
                        };
                        if libc::setrlimit(libc::RLIMIT_DATA, &lim) != 0 {
                            return Err(io::Error::last_os_error());
                        }
                    }
                    let none = libc::rlimit {
                        rlim_cur: 0,
                        rlim_max: 0,
                    };
                    libc::setrlimit(libc::RLIMIT_CORE, &none);
                    if libc::syscall(
                        libc::SYS_close_range,
                        3 as libc::c_uint,
                        libc::c_uint::MAX,
                        CLOSE_RANGE_CLOEXEC,
                    ) != 0
                    {
                        for fd in 3..1024 {
                            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
                        }
                    }
                    Ok(())
                });
            }
            let child = cmd.spawn()?;
            *self.group.lock().unwrap_or_else(|p| p.into_inner()) = Some(child.id());
            *self.marker.lock().unwrap_or_else(|p| p.into_inner()) = profile_marker.to_owned();
            Ok(child)
        }

        /// Kills every process of the conversion and waits (bounded) until none is left
        /// running, so the scratch folder is no longer in use.
        pub fn kill(&self) {
            let group = *self.group.lock().unwrap_or_else(|p| p.into_inner());
            let marker = self
                .marker
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone();
            let deadline = Instant::now() + JOB_EXIT_WAIT;
            loop {
                if let Some(pgid) = group.and_then(|g| libc::pid_t::try_from(g).ok()) {
                    // SAFETY: plain kill of a process group we created.
                    unsafe { libc::kill(-pgid, libc::SIGKILL) };
                }
                // A process that left the group (setsid) still carries the profile URL.
                procs::kill_with_arg(&marker, self.since);
                let left = group.map_or(0, |g| procs::group_members(g).len())
                    + procs::pids_with_arg(&marker, self.since).len();
                if left == 0 || Instant::now() >= deadline {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Drop for KillOnClose {
        fn drop(&mut self) {
            // Every exit path ends here: kill and wait so the scratch folder, dropped after
            // this, is no longer in use.
            self.kill();
        }
    }

    /// LibreOffice's environment: enough to run headless, nothing of the owner's session (no
    /// display, no session bus, no tokens).
    fn environment() -> Vec<(String, String)> {
        let mut env = Vec::new();
        let path = std::env::var("PATH")
            .ok()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".to_owned());
        env.push(("PATH".to_owned(), path));
        for var in ["HOME", "XDG_CACHE_HOME", "TMPDIR", "LANG"] {
            if let Ok(v) = std::env::var(var)
                && !v.is_empty()
            {
                env.push((var.to_owned(), v));
            }
        }
        env.push(("SAL_USE_VCLPLUGIN".to_owned(), "svp".to_owned()));
        env
    }
}

/// A scratch folder deleted on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> io::Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("gander-lo-{}-{nanos:x}", std::process::id()));
        std::fs::create_dir(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A file can stay briefly in use after its process exited (antivirus or indexer
        // scanning the new PDF); retry for a moment rather than leak the folder.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// `file:///C:/dir/with%20space` (Windows) or `file:///tmp/dir/with%20space` for LibreOffice's
/// `-env:UserInstallation`.
fn file_url(path: &Path) -> String {
    let forward = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from(if forward.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for c in forward.chars() {
        match c {
            ' ' => url.push_str("%20"),
            '%' => url.push_str("%25"),
            '#' => url.push_str("%23"),
            other => url.push(other),
        }
    }
    url
}

/// The `soffice` command line (everything after the executable).
fn soffice_args(profile: &Path, outdir: &Path, input: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--headless",
        "--norestore",
        "--nologo",
        "--nodefault",
        "--nolockcheck",
        "--nofirststartwizard",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    args.push(format!("-env:UserInstallation={}", file_url(profile)).into());
    args.push("--convert-to".into());
    args.push("pdf".into());
    args.push("--outdir".into());
    args.push(outdir.into());
    args.push(input.into());
    args
}

/// Converts the document behind `file` (extension `ext`) to PDF with `soffice`.
pub fn convert_to_pdf(soffice: &Path, file: &File, ext: &str, timeout: Duration) -> JobResult {
    match convert(soffice, file, ext, timeout) {
        Ok(result) => result,
        Err(_) => JobResult::HostFailure,
    }
}

fn convert(soffice: &Path, file: &File, ext: &str, timeout: Duration) -> io::Result<JobResult> {
    use std::io::{Seek, SeekFrom};
    // The extension came from the resolved file name; keep only plain characters.
    if ext.is_empty() || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Ok(JobResult::Unsupported);
    }
    let scratch = Scratch::new()?;
    let (indir, outdir, profile) = (
        scratch.0.join("in"),
        scratch.0.join("out"),
        scratch.0.join("profile"),
    );
    for d in [&indir, &outdir, &profile] {
        std::fs::create_dir(d)?;
    }
    let input = indir.join(format!("doc.{ext}"));
    {
        let mut src = file;
        src.seek(SeekFrom::Start(0))?;
        let mut dst = File::create(&input)?;
        let copied = io::copy(&mut src.take(MAX_DOC_BYTES + 1), &mut dst)?;
        if copied > MAX_DOC_BYTES {
            return Ok(JobResult::Unsupported);
        }
    }

    let job = KillOnClose::new()?;
    let mut cmd = Command::new(soffice);
    cmd.args(soffice_args(&profile, &outdir, &input))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = job.spawn(&mut cmd, &file_url(&profile))?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            job.kill();
            let _ = child.wait();
            return Ok(JobResult::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // soffice may hand the work to soffice.bin and return early on some builds; the PDF is the
    // arbiter. Kill whatever is left in the job once we have what we need.
    let pdf = outdir.join("doc.pdf");
    let grace = Instant::now() + Duration::from_secs(5);
    while !pdf.is_file() && status.success() && Instant::now() < grace {
        std::thread::sleep(Duration::from_millis(50));
    }
    job.kill();
    // The converter parsed untrusted bytes: take back only a plain file, never a link it left.
    let Ok(meta) = std::fs::symlink_metadata(&pdf) else {
        return Ok(JobResult::DecoderError);
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_PDF_BYTES {
        return Ok(JobResult::DecoderError);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    open_no_follow(&pdf)?
        .take(MAX_PDF_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PDF_BYTES {
        return Ok(JobResult::DecoderError);
    }
    Ok(JobResult::Output(bytes))
}

/// Opens `path` for reading without following a final symbolic link (Linux: `O_NOFOLLOW`).
fn open_no_follow(path: &Path) -> io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::io::Write;

    #[cfg(windows)]
    #[test]
    fn command_line_is_headless_with_a_private_profile() {
        let args = soffice_args(
            Path::new(r"C:\Temp\my scratch\profile"),
            Path::new(r"C:\Temp\my scratch\out"),
            Path::new(r"C:\Temp\my scratch\in\doc.docx"),
        );
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args[0], "--headless");
        assert!(args.contains(&"--norestore".to_owned()));
        assert!(args.contains(&"--nolockcheck".to_owned()));
        assert!(
            args.contains(&"-env:UserInstallation=file:///C:/Temp/my%20scratch/profile".to_owned()),
            "{args:?}"
        );
        let n = args.len();
        assert_eq!(
            &args[n - 5..n - 1],
            ["--convert-to", "pdf", "--outdir", r"C:\Temp\my scratch\out"]
        );
        assert_eq!(args[n - 1], r"C:\Temp\my scratch\in\doc.docx");
    }

    #[test]
    fn file_urls_escape_what_must_be_escaped() {
        assert_eq!(
            file_url(Path::new(r"C:\a b\c#d%e")),
            "file:///C:/a%20b/c%23d%25e"
        );
        assert_eq!(
            file_url(Path::new("/tmp/a b/c#d%e")),
            "file:///tmp/a%20b/c%23d%25e"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_command_line_is_headless_with_a_private_profile() {
        let args = soffice_args(
            Path::new("/tmp/my scratch/profile"),
            Path::new("/tmp/my scratch/out"),
            Path::new("/tmp/my scratch/in/doc.docx"),
        );
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args[0], "--headless");
        assert!(
            args.contains(&"-env:UserInstallation=file:///tmp/my%20scratch/profile".to_owned()),
            "{args:?}"
        );
        let n = args.len();
        assert_eq!(
            &args[n - 5..n - 1],
            ["--convert-to", "pdf", "--outdir", "/tmp/my scratch/out"]
        );
    }

    /// A stand-in `soffice`: a batch file that finds `--outdir <dir>` and copies `fixture.pdf`
    /// (next to it) to `<dir>\doc.pdf`, like `--convert-to pdf` of `doc.<ext>` would.
    #[cfg(windows)]
    fn fake_soffice(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("soffice.bat");
        let mut f = File::create(&path).unwrap();
        f.write_all(body.as_bytes()).unwrap();
        path
    }

    /// A stand-in `soffice` shell script (Linux).
    #[cfg(not(windows))]
    fn fake_soffice(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("soffice");
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[cfg(not(windows))]
    fn copying_script() -> String {
        "#!/bin/sh\nHERE=$(dirname \"$0\")\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = --outdir ]; then cp \"$HERE/fixture.pdf\" \"$2/doc.pdf\"; exit 0; fi\n  shift\ndone\nexit 2\n".to_owned()
    }

    #[cfg(not(windows))]
    const FAILING_SCRIPT: &str = "#!/bin/sh\nexit 1\n";
    #[cfg(windows)]
    const FAILING_SCRIPT: &str = "@echo off\r\nexit /b 1\r\n";

    /// Hangs; on Linux it also leaves a background child behind, which the group kill must end.
    #[cfg(not(windows))]
    const HANGING_SCRIPT: &str = "#!/bin/sh\nsleep 60 &\nsleep 60\n";
    #[cfg(windows)]
    const HANGING_SCRIPT: &str = "@echo off\r\nping -n 60 127.0.0.1 >nul\r\n";

    /// The stand-in script. `shift` also shifts %0, so the script folder is captured first.
    #[cfg(windows)]
    fn copying_script() -> String {
        [
            "@echo off",
            "set \"HERE=%~dp0\"",
            ":loop",
            "if \"%~1\"==\"\" exit /b 2",
            "if \"%~1\"==\"--outdir\" goto found",
            "shift",
            "goto loop",
            ":found",
            "copy /y \"%HERE%fixture.pdf\" \"%~2\\doc.pdf\" >nul",
            "exit /b 0",
            "",
        ]
        .join("\r\n")
    }

    /// The tests look for leftover scratch folders in the shared temp directory, so they must
    /// not overlap each other.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn work_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gander-lotest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn all_scratch_dirs() -> Vec<String> {
        std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(&format!("gander-lo-{}-", std::process::id())))
            .collect()
    }

    /// Scratch folders of this process that did not exist when the test binary started. The
    /// process id alone is not enough: a folder left by an earlier process whose id Windows has
    /// since recycled carries the same prefix (seen in looped runs).
    fn scratch_dirs() -> Vec<String> {
        static AT_START: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        let at_start = AT_START.get_or_init(all_scratch_dirs);
        all_scratch_dirs()
            .into_iter()
            .filter(|n| !at_start.contains(n))
            .collect()
    }

    #[test]
    fn conversion_returns_the_pdf_and_cleans_up() {
        let _serial = serial();
        assert!(scratch_dirs().is_empty());
        let dir = work_dir("ok");
        std::fs::write(dir.join("fixture.pdf"), b"%PDF-1.4 stand-in").unwrap();
        let soffice = fake_soffice(&dir, &copying_script());
        let doc = dir.join("in.docx");
        std::fs::write(&doc, b"not really a document").unwrap();
        let result = convert_to_pdf(
            &soffice,
            &File::open(&doc).unwrap(),
            "docx",
            Duration::from_secs(30),
        );
        assert_eq!(result, JobResult::Output(b"%PDF-1.4 stand-in".to_vec()));
        assert!(
            scratch_dirs().is_empty(),
            "scratch removed: {:?}",
            scratch_dirs()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failing_converter_is_a_decoder_error() {
        let _serial = serial();
        assert!(scratch_dirs().is_empty());
        let dir = work_dir("fail");
        let soffice = fake_soffice(&dir, FAILING_SCRIPT);
        let doc = dir.join("in.docx");
        std::fs::write(&doc, b"x").unwrap();
        let result = convert_to_pdf(
            &soffice,
            &File::open(&doc).unwrap(),
            "docx",
            Duration::from_secs(30),
        );
        assert_eq!(result, JobResult::DecoderError);
        // A missing executable is a host failure, not a verdict on the document.
        let result = convert_to_pdf(
            &dir.join("no-such-soffice.exe"),
            &File::open(&doc).unwrap(),
            "docx",
            Duration::from_secs(30),
        );
        assert_eq!(result, JobResult::HostFailure);
        // An odd extension is refused before anything is copied or run.
        let result = convert_to_pdf(
            &soffice,
            &File::open(&doc).unwrap(),
            "d/../x",
            Duration::from_secs(1),
        );
        assert_eq!(result, JobResult::Unsupported);
        assert!(scratch_dirs().is_empty(), "{:?}", scratch_dirs());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_hung_converter_is_killed_at_the_timeout() {
        let _serial = serial();
        assert!(scratch_dirs().is_empty());
        let dir = work_dir("hang");
        let soffice = fake_soffice(&dir, HANGING_SCRIPT);
        let doc = dir.join("in.docx");
        std::fs::write(&doc, b"x").unwrap();
        let started = Instant::now();
        let result = convert_to_pdf(
            &soffice,
            &File::open(&doc).unwrap(),
            "docx",
            Duration::from_millis(700),
        );
        assert_eq!(result, JobResult::TimedOut);
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        assert!(scratch_dirs().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
