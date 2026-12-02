// SPDX-License-Identifier: Apache-2.0
//! One host per data directory and desktop session.
//!
//! The Start menu entry and the sign-in task both start `gander-host.exe`. Without a guard a
//! second start would run a second tray icon and a second copy of the UI beside the first (its
//! listener would fail to bind and retry quietly, because the sockets are exclusive). So the host
//! takes a named mutex first; a host that finds it taken does not start. If it was started with
//! `--open` it first tells the running host to open its settings window, through a named event,
//! which is what makes "Gander" in the Start menu work while the tray application already runs.
//!
//! The names live in the session's `Local\` namespace and contain a hash of the data directory, so
//! hosts with different `--data-dir`s (tests, a second profile) do not see each other. Nothing is
//! written to disk and nothing is sent over the network.
//!
//! On Linux (ADR-0009 #13) the guard is an exclusive `flock` on
//! `$XDG_RUNTIME_DIR/gander/<key>.lock` and the open request is one line over the unix socket
//! `<key>.sock` beside it. The folder is the user's own runtime directory (0700, made by logind),
//! so only the same user can connect, and the listener also checks the peer's uid. The kernel
//! drops the lock when the host exits, even after a crash; a stale socket file is replaced by the
//! next host that takes the lock.

use std::path::Path;

/// Whether this process is the host for its data directory.
#[derive(Debug)]
pub enum Instance {
    /// Nobody else is running: keep the guard for as long as the host runs.
    First(Guard),
    /// Another host holds the data directory.
    Running,
}

/// The name part shared by the mutex and the event: a short hash of the normalised data directory.
pub fn key(data_dir: &Path) -> String {
    let normalised = data_dir
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned();
    // Windows paths compare case-insensitively; Linux file names do not (ADR-0009 #3).
    let normalised = if cfg!(windows) {
        normalised.to_lowercase()
    } else {
        normalised
    };
    let hash = blake3::hash(normalised.as_bytes());
    hash.as_bytes()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(windows)]
pub use imp::{Guard, acquire, signal_open};

#[cfg(target_os = "linux")]
pub use linux::{Guard, acquire, runtime_dir, signal_open};

#[cfg(not(any(windows, target_os = "linux")))]
pub use stub::{Guard, acquire, signal_open};

#[cfg(windows)]
mod imp {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
        WaitForSingleObject,
    };

    use super::{Instance, key};

    fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn mutex_name(data_dir: &Path) -> Vec<u16> {
        wide(&format!("Local\\Gander.Host.{}", key(data_dir)))
    }

    fn event_name(data_dir: &Path) -> Vec<u16> {
        wide(&format!("Local\\Gander.Host.{}.Open", key(data_dir)))
    }

    /// A kernel handle that may be used from another thread (named events are thread safe).
    #[derive(Clone, Copy)]
    struct SendHandle(HANDLE);

    // SAFETY: a kernel object handle is a process-wide token; the calls made with it here
    // (`WaitForSingleObject`, `SetEvent`, `CloseHandle`) are safe from any thread.
    unsafe impl Send for SendHandle {}
    // SAFETY: as above; the handle is only read.
    unsafe impl Sync for SendHandle {}

    /// Holds the data directory for this process: the mutex, and the event other starts signal.
    /// Dropping it (the host exiting) releases both.
    #[derive(Debug)]
    pub struct Guard {
        mutex: SendHandle,
        event: SendHandle,
        stop: Arc<AtomicBool>,
    }

    impl SendHandle {
        /// The raw handle. Reading it through a method makes a closure capture the whole wrapper
        /// (and so its `Send`), not the raw pointer field.
        fn get(self) -> HANDLE {
            self.0
        }
    }

    impl std::fmt::Debug for SendHandle {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("HANDLE")
        }
    }

    impl Guard {
        /// Calls `on_open` (on a background thread) each time another start asks this host to open
        /// its window. The thread ends when the guard is dropped.
        pub fn on_open(&self, on_open: impl Fn() + Send + 'static) {
            let event = self.event;
            let stop = Arc::clone(&self.stop);
            std::thread::Builder::new()
                .name("gander-open-requests".to_owned())
                .spawn(move || {
                    loop {
                        // SAFETY: `event` stays open until the guard is dropped, which sets
                        // `stop` and signals the event before closing it; this thread then ends
                        // without touching the handle again.
                        let waited = unsafe { WaitForSingleObject(event.get(), INFINITE) };
                        if stop.load(Ordering::SeqCst) || waited != WAIT_OBJECT_0 {
                            return;
                        }
                        on_open();
                    }
                })
                .map(drop)
                .unwrap_or_else(|e| eprintln!("could not start the open-request thread: {e}"));
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // SAFETY: both handles were created by `acquire` and are closed exactly once, here.
            // Signalling first wakes the watcher thread so it sees `stop` and ends. The thread
            // may still be between its wait and its stop check; it never uses the handle after
            // that check, and a closed handle only makes the wait return an error.
            unsafe {
                SetEvent(self.event.0);
                CloseHandle(self.event.0);
                CloseHandle(self.mutex.0);
            }
        }
    }

    /// Takes the data directory, or reports that another host has it. If the mutex cannot be
    /// created at all (which does not happen in a normal session) the host starts anyway: not
    /// being able to guard against a second copy is no reason to refuse the first.
    pub fn acquire(data_dir: &Path) -> Instance {
        let name = mutex_name(data_dir);
        // SAFETY: `name` is a NUL-terminated wide string that outlives the call; a null security
        // attribute pointer means the default.
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        // SAFETY: reads the calling thread's last error, directly after the call above.
        let last_error = unsafe { GetLastError() };
        if mutex.is_null() {
            return Instance::First(Guard::detached());
        }
        if last_error == ERROR_ALREADY_EXISTS {
            // SAFETY: `mutex` is the handle just returned for the existing mutex.
            unsafe { CloseHandle(mutex) };
            return Instance::Running;
        }
        let event_name = event_name(data_dir);
        // SAFETY: as for the mutex; auto-reset, initially not signalled.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr()) };
        Instance::First(Guard {
            mutex: SendHandle(mutex),
            event: SendHandle(event),
            stop: Arc::new(AtomicBool::new(false)),
        })
    }

    impl Guard {
        /// A guard that holds nothing, for the case where the mutex could not be created.
        fn detached() -> Self {
            Self {
                mutex: SendHandle(std::ptr::null_mut()),
                // A null event makes `WaitForSingleObject` fail at once, so `on_open` ends.
                event: SendHandle(std::ptr::null_mut()),
                stop: Arc::new(AtomicBool::new(true)),
            }
        }
    }

    /// Asks the running host for this data directory to open its window. `false` if there is none.
    pub fn signal_open(data_dir: &Path) -> bool {
        let name = event_name(data_dir);
        // SAFETY: `name` is a NUL-terminated wide string that outlives the call.
        let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
        if event.is_null() {
            return false;
        }
        // SAFETY: `event` was just opened with the right to set it, and is closed once.
        let set = unsafe { SetEvent(event) };
        // SAFETY: see above.
        unsafe { CloseHandle(event) };
        set != 0
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use rustix::fs::{FlockOperation, flock};

    use super::{Instance, key};

    /// The one request a second start may send.
    const OPEN_REQUEST: &str = "open";

    /// `$XDG_RUNTIME_DIR/gander`, or `None` when the session has no runtime directory (a bare
    /// `ssh` login): there is then nothing safe to share between starts.
    pub fn runtime_dir() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
        base.is_absolute().then(|| base.join("gander"))
    }

    fn paths(dir: &Path, data_dir: &Path) -> (PathBuf, PathBuf) {
        let k = key(data_dir);
        (dir.join(format!("{k}.lock")), dir.join(format!("{k}.sock")))
    }

    /// Holds the lock file (and so the data directory) and the listening socket. Dropping it (the
    /// host exiting) releases the lock and removes the socket.
    #[derive(Debug)]
    pub struct Guard {
        lock: Option<std::fs::File>,
        listener: Option<Arc<UnixListener>>,
        socket: Option<PathBuf>,
        stop: Arc<AtomicBool>,
    }

    impl Guard {
        fn detached() -> Self {
            Self {
                lock: None,
                listener: None,
                socket: None,
                stop: Arc::new(AtomicBool::new(true)),
            }
        }

        /// Calls `on_open` (on a background thread) each time another start asks this host to open
        /// its window. The thread ends when the guard is dropped.
        pub fn on_open(&self, on_open: impl Fn() + Send + 'static) {
            let Some(listener) = self.listener.clone() else {
                return;
            };
            let stop = Arc::clone(&self.stop);
            std::thread::Builder::new()
                .name("gander-open-requests".to_owned())
                .spawn(move || {
                    for conn in listener.incoming() {
                        if stop.load(Ordering::SeqCst) {
                            return;
                        }
                        let Ok(conn) = conn else { continue };
                        if is_open_request(conn) {
                            on_open();
                        }
                    }
                })
                .map(drop)
                .unwrap_or_else(|e| eprintln!("could not start the open-request thread: {e}"));
        }
    }

    /// Reads one short line from a peer of the same user; `true` for an open request.
    fn is_open_request(conn: UnixStream) -> bool {
        let same_user = rustix::net::sockopt::socket_peercred(&conn)
            .is_ok_and(|cred| cred.uid == rustix::process::getuid());
        if !same_user {
            return false;
        }
        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        // At most 64 bytes, so a peer cannot make the host buffer much.
        let mut reader = BufReader::new(std::io::Read::take(conn, 64));
        reader.read_line(&mut line).is_ok() && line.trim_end() == OPEN_REQUEST
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(socket) = self.socket.take() {
                // Wakes the accept loop so it sees `stop`, then removes the socket while the lock
                // is still held (no newer host can have bound it yet).
                drop(UnixStream::connect(&socket));
                let _ = std::fs::remove_file(&socket);
            }
            // Closing the file releases the lock; the lock file itself stays (removing it would
            // race with a host that is opening it).
            drop(self.lock.take());
        }
    }

    /// Takes the data directory, or reports that another host has it. Without a usable runtime
    /// directory the host starts anyway, like the Windows guard when its mutex cannot be made.
    pub fn acquire(data_dir: &Path) -> Instance {
        match runtime_dir() {
            Some(dir) => acquire_in(&dir, data_dir),
            None => Instance::First(Guard::detached()),
        }
    }

    pub(super) fn acquire_in(dir: &Path, data_dir: &Path) -> Instance {
        if std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .is_err()
        {
            return Instance::First(Guard::detached());
        }
        let (lock_path, socket_path) = paths(dir, data_dir);
        let Ok(lock) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc_o_nofollow())
            .open(&lock_path)
        else {
            return Instance::First(Guard::detached());
        };
        match flock(&lock, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => {}
            Err(rustix::io::Errno::WOULDBLOCK) => return Instance::Running,
            Err(_) => return Instance::First(Guard::detached()),
        }
        // A socket file left by a host that crashed: the lock proves nobody serves it.
        let _ = std::fs::remove_file(&socket_path);
        let listener = UnixListener::bind(&socket_path).ok().map(Arc::new);
        let socket = listener.as_ref().map(|_| socket_path);
        Instance::First(Guard {
            lock: Some(lock),
            listener,
            socket,
            stop: Arc::new(AtomicBool::new(false)),
        })
    }

    /// `O_NOFOLLOW`: the lock file is never reached through a symbolic link.
    fn libc_o_nofollow() -> i32 {
        i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0)
    }

    /// Asks the running host for this data directory to open its window. `false` if there is none.
    pub fn signal_open(data_dir: &Path) -> bool {
        runtime_dir().is_some_and(|dir| signal_open_in(&dir, data_dir))
    }

    pub(super) fn signal_open_in(dir: &Path, data_dir: &Path) -> bool {
        let (_, socket_path) = paths(dir, data_dir);
        let Ok(mut conn) = UnixStream::connect(&socket_path) else {
            return false;
        };
        let _ = conn.set_write_timeout(Some(Duration::from_secs(2)));
        conn.write_all(format!("{OPEN_REQUEST}\n").as_bytes())
            .is_ok()
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod stub {
    use std::path::Path;

    use super::Instance;

    /// There is no guard on this platform yet.
    #[derive(Debug)]
    pub struct Guard;

    impl Guard {
        /// Never called back: nothing can ask.
        pub fn on_open(&self, _on_open: impl Fn() + Send + 'static) {}
    }

    /// Always the first: the other hosts do not exist yet.
    pub fn acquire(_data_dir: &Path) -> Instance {
        Instance::First(Guard)
    }

    /// There is never another host to ask.
    pub fn signal_open(_data_dir: &Path) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data directory name no other process uses, so the tests never meet a real host.
    #[cfg(windows)]
    fn unique_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::path::PathBuf::from(format!(
            "C:/gander-single-instance-test/{tag}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[cfg(windows)]
    #[test]
    fn the_key_ignores_case_slashes_and_a_trailing_separator() {
        assert_eq!(
            key(Path::new("C:\\Users\\A\\Gander\\")),
            key(Path::new("c:/users/a/gander"))
        );
        assert_ne!(key(Path::new("C:/a")), key(Path::new("C:/b")));
        assert_eq!(key(Path::new("C:/a")).len(), 16);
    }

    #[cfg(windows)]
    #[test]
    fn a_second_start_finds_the_first_and_a_free_directory_is_free() {
        let dir = unique_dir("second");
        let first = acquire(&dir);
        assert!(matches!(first, Instance::First(_)));
        assert!(matches!(acquire(&dir), Instance::Running));
        // Another directory is its own host.
        assert!(matches!(acquire(&unique_dir("other")), Instance::First(_)));
        // Releasing the first frees the directory.
        drop(first);
        assert!(matches!(acquire(&dir), Instance::First(_)));
    }

    #[cfg(windows)]
    #[test]
    fn asking_to_open_reaches_the_running_host() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};

        let dir = unique_dir("open");
        assert!(!signal_open(&dir), "nobody to ask yet");
        let Instance::First(guard) = acquire(&dir) else {
            panic!("the directory is free");
        };
        let opened = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&opened);
        guard.on_open(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        assert!(signal_open(&dir));
        let deadline = Instant::now() + Duration::from_secs(5);
        while opened.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        drop(guard);
        assert!(!signal_open(&dir), "the event is gone with the host");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_key_ignores_a_trailing_separator_but_not_case() {
        assert_eq!(
            key(Path::new("/home/a/.local/share/gander/")),
            key(Path::new("/home/a/.local/share/gander"))
        );
        assert_ne!(key(Path::new("/a/Gander")), key(Path::new("/a/gander")));
        assert_eq!(key(Path::new("/a")).len(), 16);
    }

    /// A private runtime folder for one test (the real `$XDG_RUNTIME_DIR` is not touched).
    #[cfg(target_os = "linux")]
    struct Runtime(std::path::PathBuf);

    #[cfg(target_os = "linux")]
    impl Runtime {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            // Short: a unix socket path has a 108-byte limit.
            let dir =
                std::env::temp_dir().join(format!("gsi-{tag}-{}-{nanos}", std::process::id()));
            Self(dir)
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for Runtime {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_a_second_start_finds_the_first_and_a_free_directory_is_free() {
        use std::os::unix::fs::PermissionsExt as _;
        let rt = Runtime::new("second");
        let dir = std::path::PathBuf::from("/data/gander-a");
        let first = linux::acquire_in(&rt.0, &dir);
        assert!(matches!(first, Instance::First(_)));
        let mode = std::fs::metadata(&rt.0).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "the runtime folder is private");
        assert!(matches!(linux::acquire_in(&rt.0, &dir), Instance::Running));
        assert!(matches!(
            linux::acquire_in(&rt.0, std::path::Path::new("/data/gander-b")),
            Instance::First(_)
        ));
        drop(first);
        assert!(matches!(linux::acquire_in(&rt.0, &dir), Instance::First(_)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_asking_to_open_reaches_the_running_host() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};

        let rt = Runtime::new("open");
        let dir = std::path::PathBuf::from("/data/gander-open");
        assert!(!linux::signal_open_in(&rt.0, &dir), "nobody to ask yet");
        let Instance::First(guard) = linux::acquire_in(&rt.0, &dir) else {
            panic!("the directory is free");
        };
        let opened = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&opened);
        guard.on_open(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        assert!(linux::signal_open_in(&rt.0, &dir));
        let deadline = Instant::now() + Duration::from_secs(5);
        while opened.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        drop(guard);
        assert!(
            !linux::signal_open_in(&rt.0, &dir),
            "the socket is gone with the host"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_a_stale_socket_from_a_crashed_host_is_replaced() {
        let rt = Runtime::new("stale");
        let dir = std::path::PathBuf::from("/data/gander-stale");
        std::fs::create_dir_all(&rt.0).unwrap();
        let stale = rt.0.join(format!("{}.sock", key(&dir)));
        drop(std::os::unix::net::UnixListener::bind(&stale).unwrap());
        assert!(stale.exists());
        let Instance::First(guard) = linux::acquire_in(&rt.0, &dir) else {
            panic!("a stale socket does not hold the directory");
        };
        assert!(linux::signal_open_in(&rt.0, &dir));
        drop(guard);
    }
}
