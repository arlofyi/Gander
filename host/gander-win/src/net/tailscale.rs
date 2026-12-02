// SPDX-License-Identifier: Apache-2.0
//! Backends for [`TailscaleLocal`]: the LocalAPI (primary; a named pipe on Windows, a unix
//! socket on Linux) and the `tailscale` CLI (fallback and debugging aid). Both talk only to the
//! LOCAL tailscaled.
//!
//! Linux (ADR-0009 #4, measured with tailscaled 1.104 on Ubuntu 26.04): the socket is
//! `/run/tailscale/tailscaled.sock` (`/var/run/...` on older layouts), mode `0666`; the same
//! HTTP/1.1 request with `Host: local-tailscaled.sock` answers `status` and `whois` for an
//! unprivileged user (the daemon checks the peer credentials, read-only calls are allowed). The
//! socket supports read/write timeouts, so no worker thread is needed there.
//!
//! Pipe facts measured by the identity spike (`docs/specs/2026-11-01-identity-spike-findings.md`):
//!
//! - The pipe must be opened with `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`; a plain open
//!   gets HTTP 401 ("Unable to impersonate ..."). A 401 is mapped to "LocalAPI refused this
//!   process" so [`Fallback`] moves on to the CLI.
//! - 404 means "no network identity" (loopback, LAN, not a tailnet node).
//! - One connection per request with `Connection: close`; retry on `ERROR_PIPE_BUSY`.
//! - Synchronous pipe reads cannot time out, so every call runs on a worker thread and is
//!   abandoned after [`CALL_TIMEOUT`].
//!
//! The pipe's DACL admits BUILTIN\Users; it is not a security gate for Gander.

use std::io::{Read, Write};
use std::net::SocketAddr;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use gander_core::net::localapi::{
    MAX_RESPONSE, PREFS_PATH, STATUS_PATH, build_get, parse_response, whois_path,
};
use gander_core::net::tailscale::{
    Fallback, TailscaleError, TailscaleLocal, TailscaleStatus, WhoIsAnswer, is_not_found_message,
    parse_shields_up, parse_status, parse_whois,
};
#[cfg(windows)]
use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;

/// The LocalAPI named pipe on Windows.
#[cfg(windows)]
pub const LOCALAPI_PIPE: &str = r"\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled";

/// Longest a single LocalAPI or CLI call may take.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// The LocalAPI unix sockets on Linux, in the order they are tried.
#[cfg(target_os = "linux")]
pub const LOCALAPI_SOCKETS: [&str; 2] = [
    "/run/tailscale/tailscaled.sock",
    "/var/run/tailscale/tailscaled.sock",
];

#[cfg(windows)]
const PIPE_BUSY_RETRIES: u32 = 10;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs `f` on a worker thread and waits at most `timeout`.
fn with_timeout<T: Send + 'static>(
    timeout: Duration,
    what: &'static str,
    f: impl FnOnce() -> Result<T, TailscaleError> + Send + 'static,
) -> Result<T, TailscaleError> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name(format!("gander-tailscale-{what}"))
        .spawn(move || {
            let _ = tx.send(f());
        })
        .map_err(|e| TailscaleError::Request(format!("{what}: spawn: {e}")))?;
    rx.recv_timeout(timeout)
        .map_err(|_| TailscaleError::Request(format!("{what}: timed out")))?
}

/// The LocalAPI over the named pipe.
#[cfg(windows)]
#[derive(Debug, Clone)]
pub struct LocalApiPipe {
    pipe: String,
    timeout: Duration,
}

#[cfg(windows)]
impl Default for LocalApiPipe {
    fn default() -> Self {
        Self {
            pipe: LOCALAPI_PIPE.to_owned(),
            timeout: CALL_TIMEOUT,
        }
    }
}

/// HTTP status and body of one LocalAPI call.
type Raw = (u16, Vec<u8>);

#[cfg(windows)]
impl LocalApiPipe {
    /// Uses another pipe path (tests).
    pub fn with_pipe(pipe: impl Into<String>) -> Self {
        Self {
            pipe: pipe.into(),
            timeout: CALL_TIMEOUT,
        }
    }

    fn get(&self, path: String) -> Result<Raw, TailscaleError> {
        let pipe = self.pipe.clone();
        with_timeout(self.timeout, "localapi", move || get_blocking(&pipe, &path))
    }

    fn get_ok(&self, path: String) -> Result<Vec<u8>, TailscaleError> {
        match self.get(path)? {
            (200, body) => Ok(body),
            (status, body) => Err(status_error(status, &body)),
        }
    }
}

fn status_error(status: u16, body: &[u8]) -> TailscaleError {
    match status {
        401 => TailscaleError::Request("LocalAPI refused this process (401)".into()),
        403 => TailscaleError::Request("LocalAPI rejected the request (403)".into()),
        _ => {
            // Body is daemon text; keep it short and never echo it whole.
            let text = String::from_utf8_lossy(&body[..body.len().min(120)]).into_owned();
            TailscaleError::Request(format!("LocalAPI status {status}: {}", text.trim()))
        }
    }
}

#[cfg(windows)]
fn get_blocking(pipe: &str, path: &str) -> Result<Raw, TailscaleError> {
    let mut attempt = 0;
    let mut file = loop {
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            // std adds SECURITY_SQOS_PRESENT when QoS flags are given.
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(pipe);
        match opened {
            Ok(f) => break f,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                attempt += 1;
                if attempt > PIPE_BUSY_RETRIES {
                    return Err(TailscaleError::Request("LocalAPI pipe busy".into()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(TailscaleError::Unavailable(
                    "LocalAPI pipe not found (tailscaled not running?)".into(),
                ));
            }
            Err(e) => return Err(TailscaleError::Request(format!("LocalAPI pipe: {e}"))),
        }
    };
    file.write_all(&build_get(path))
        .map_err(|e| TailscaleError::Request(format!("LocalAPI write: {e}")))?;
    let mut raw = Vec::new();
    (&mut file)
        .take(MAX_RESPONSE as u64 + 64 * 1024)
        .read_to_end(&mut raw)
        .map_err(|e| TailscaleError::Request(format!("LocalAPI read: {e}")))?;
    let resp = parse_response(&raw)?;
    Ok((resp.status, resp.body))
}

#[cfg(windows)]
impl TailscaleLocal for LocalApiPipe {
    fn whois(&self, addr: SocketAddr) -> Result<WhoIsAnswer, TailscaleError> {
        match self.get(whois_path(addr))? {
            (200, body) => parse_whois(&body),
            (404, _) => Ok(WhoIsAnswer::NotFound),
            (status, body) => Err(status_error(status, &body)),
        }
    }

    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        parse_status(&self.get_ok(STATUS_PATH.to_owned())?)
    }

    fn shields_up(&self) -> Result<bool, TailscaleError> {
        parse_shields_up(&self.get_ok(PREFS_PATH.to_owned())?)
    }
}

/// The LocalAPI over the unix socket (Linux).
#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
pub struct LocalApiSocket {
    sockets: Vec<PathBuf>,
    timeout: Duration,
}

#[cfg(target_os = "linux")]
impl Default for LocalApiSocket {
    fn default() -> Self {
        Self {
            sockets: LOCALAPI_SOCKETS.iter().map(PathBuf::from).collect(),
            timeout: CALL_TIMEOUT,
        }
    }
}

#[cfg(target_os = "linux")]
impl LocalApiSocket {
    /// Uses another socket path (tests).
    pub fn with_socket(socket: impl Into<PathBuf>) -> Self {
        Self {
            sockets: vec![socket.into()],
            timeout: CALL_TIMEOUT,
        }
    }

    fn get(&self, path: &str) -> Result<Raw, TailscaleError> {
        let mut missing = true;
        let mut last = None;
        for socket in &self.sockets {
            match socket_get(socket, path, self.timeout) {
                Err(TailscaleError::Unavailable(_)) => continue,
                Err(e) => {
                    missing = false;
                    last = Some(e);
                }
                Ok(raw) => return Ok(raw),
            }
        }
        match last {
            Some(e) if !missing => Err(e),
            _ => Err(TailscaleError::Unavailable(
                "LocalAPI socket not found (tailscaled not running?)".into(),
            )),
        }
    }

    fn get_ok(&self, path: &str) -> Result<Vec<u8>, TailscaleError> {
        match self.get(path)? {
            (200, body) => Ok(body),
            (status, body) => Err(status_error(status, &body)),
        }
    }
}

#[cfg(target_os = "linux")]
fn socket_get(socket: &Path, path: &str, timeout: Duration) -> Result<Raw, TailscaleError> {
    use std::os::unix::net::UnixStream;
    let mut stream = match UnixStream::connect(socket) {
        Ok(s) => s,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Err(TailscaleError::Unavailable(format!(
                "LocalAPI socket {}: {e}",
                socket.display()
            )));
        }
        Err(e) => return Err(TailscaleError::Request(format!("LocalAPI socket: {e}"))),
    };
    let io_err = |what: &str, e: std::io::Error| {
        if matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ) {
            TailscaleError::Request(format!("localapi: {what} timed out"))
        } else {
            TailscaleError::Request(format!("LocalAPI {what}: {e}"))
        }
    };
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map_err(|e| io_err("socket", e))?;
    stream
        .write_all(&build_get(path))
        .map_err(|e| io_err("write", e))?;
    let deadline = std::time::Instant::now() + timeout;
    let mut raw = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let limit = MAX_RESPONSE + 64 * 1024;
    loop {
        if std::time::Instant::now() > deadline {
            return Err(TailscaleError::Request("localapi: timed out".into()));
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if raw.len() > limit {
                    break; // parse_response refuses the oversized body
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io_err("read", e)),
        }
    }
    let resp = parse_response(&raw)?;
    Ok((resp.status, resp.body))
}

#[cfg(target_os = "linux")]
impl TailscaleLocal for LocalApiSocket {
    fn whois(&self, addr: SocketAddr) -> Result<WhoIsAnswer, TailscaleError> {
        match self.get(&whois_path(addr))? {
            (200, body) => parse_whois(&body),
            (404, _) => Ok(WhoIsAnswer::NotFound),
            (status, body) => Err(status_error(status, &body)),
        }
    }

    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        parse_status(&self.get_ok(STATUS_PATH)?)
    }

    fn shields_up(&self) -> Result<bool, TailscaleError> {
        parse_shields_up(&self.get_ok(PREFS_PATH)?)
    }
}

/// The `tailscale` CLI (v1.56+): `whois --json`, `status --json`, `debug prefs`.
#[derive(Debug, Clone)]
pub struct TailscaleCli {
    exe: PathBuf,
    timeout: Duration,
}

impl TailscaleCli {
    /// Finds `tailscale.exe` on `PATH` or in `%ProgramFiles%\Tailscale`.
    #[cfg(windows)]
    pub fn locate() -> Option<Self> {
        let on_path = std::env::var_os("PATH").and_then(|p| {
            std::env::split_paths(&p)
                .map(|d| d.join("tailscale.exe"))
                .find(|c| c.is_file())
        });
        let program_files = std::env::var_os("ProgramFiles")
            .map(|p| PathBuf::from(p).join("Tailscale").join("tailscale.exe"))
            .filter(|c| c.is_file());
        on_path.or(program_files).map(Self::with_exe)
    }

    /// Finds `tailscale` on `PATH` or in `/usr/bin`, `/usr/sbin`, `/usr/local/bin`.
    #[cfg(target_os = "linux")]
    pub fn locate() -> Option<Self> {
        let on_path = std::env::var_os("PATH").and_then(|p| {
            std::env::split_paths(&p)
                .filter(|d| d.is_absolute())
                .map(|d| d.join("tailscale"))
                .find(|c| c.is_file())
        });
        let fixed = [
            "/usr/bin/tailscale",
            "/usr/sbin/tailscale",
            "/usr/local/bin/tailscale",
        ]
        .iter()
        .map(PathBuf::from)
        .find(|c| c.is_file());
        on_path.or(fixed).map(Self::with_exe)
    }

    /// Uses a specific executable.
    pub fn with_exe(exe: PathBuf) -> Self {
        Self {
            exe,
            timeout: CALL_TIMEOUT,
        }
    }

    fn run(&self, args: &[String]) -> Result<(bool, Vec<u8>, String), TailscaleError> {
        let exe = self.exe.clone();
        let args = args.to_vec();
        with_timeout(self.timeout, "cli", move || {
            let mut cmd = Command::new(&exe);
            cmd.args(&args).stdin(Stdio::null());
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let out = cmd
                .output()
                .map_err(|e| TailscaleError::Unavailable(format!("tailscale CLI: {e}")))?;
            let stderr = String::from_utf8_lossy(&out.stderr[..out.stderr.len().min(200)])
                .trim()
                .to_owned();
            Ok((out.status.success(), out.stdout, stderr))
        })
    }

    fn run_ok(&self, args: &[&str]) -> Result<Vec<u8>, TailscaleError> {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        match self.run(&args)? {
            (true, out, _) => Ok(out),
            (false, _, err) => Err(TailscaleError::Request(format!("tailscale CLI: {err}"))),
        }
    }
}

impl TailscaleLocal for TailscaleCli {
    fn whois(&self, addr: SocketAddr) -> Result<WhoIsAnswer, TailscaleError> {
        let args = vec!["whois".to_owned(), "--json".to_owned(), addr.to_string()];
        match self.run(&args)? {
            (true, out, _) => parse_whois(&out),
            (false, _, err) if is_not_found_message(&err) => Ok(WhoIsAnswer::NotFound),
            (false, _, err) => Err(TailscaleError::Request(format!("tailscale whois: {err}"))),
        }
    }

    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        parse_status(&self.run_ok(&["status", "--json"])?)
    }

    fn shields_up(&self) -> Result<bool, TailscaleError> {
        // `debug prefs` is a debug command; the pipe's `/prefs` is the primary source.
        parse_shields_up(&self.run_ok(&["debug", "prefs"])?)
    }
}

/// A backend that is never available (no CLI found).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTailscale;

impl TailscaleLocal for NoTailscale {
    fn whois(&self, _: SocketAddr) -> Result<WhoIsAnswer, TailscaleError> {
        Err(TailscaleError::Unavailable(
            "tailscale not installed".into(),
        ))
    }
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        Err(TailscaleError::Unavailable(
            "tailscale not installed".into(),
        ))
    }
    fn shields_up(&self) -> Result<bool, TailscaleError> {
        Err(TailscaleError::Unavailable(
            "tailscale not installed".into(),
        ))
    }
}

/// CLI backend if found, else [`NoTailscale`].
#[derive(Debug)]
pub enum CliOrNone {
    /// The CLI.
    Cli(TailscaleCli),
    /// Not installed.
    None(NoTailscale),
}

impl TailscaleLocal for CliOrNone {
    fn whois(&self, addr: SocketAddr) -> Result<WhoIsAnswer, TailscaleError> {
        match self {
            CliOrNone::Cli(c) => c.whois(addr),
            CliOrNone::None(n) => n.whois(addr),
        }
    }
    fn status(&self) -> Result<TailscaleStatus, TailscaleError> {
        match self {
            CliOrNone::Cli(c) => c.status(),
            CliOrNone::None(n) => n.status(),
        }
    }
    fn shields_up(&self) -> Result<bool, TailscaleError> {
        match self {
            CliOrNone::Cli(c) => c.shields_up(),
            CliOrNone::None(n) => n.shields_up(),
        }
    }
}

/// The production backend: LocalAPI pipe first, CLI on failure.
#[cfg(windows)]
pub fn system_tailscale() -> Fallback<LocalApiPipe, CliOrNone> {
    let cli = TailscaleCli::locate().map_or(CliOrNone::None(NoTailscale), CliOrNone::Cli);
    Fallback::new(LocalApiPipe::default(), cli)
}

/// The production backend: LocalAPI socket first, CLI on failure.
#[cfg(target_os = "linux")]
pub fn system_tailscale() -> Fallback<LocalApiSocket, CliOrNone> {
    let cli = TailscaleCli::locate().map_or(CliOrNone::None(NoTailscale), CliOrNone::Cli);
    Fallback::new(LocalApiSocket::default(), cli)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn missing_pipe_is_unavailable() {
        let p = LocalApiPipe::with_pipe(r"\\.\pipe\gander-test-no-such-pipe-7f3a");
        let err = p.status().unwrap_err();
        assert!(matches!(err, TailscaleError::Unavailable(_)), "{err}");
    }

    #[test]
    fn status_error_mapping() {
        assert!(
            status_error(401, b"")
                .to_string()
                .contains("refused this process")
        );
        assert!(status_error(500, &[b'x'; 1000]).to_string().len() < 200);
    }

    /// Live check against the local tailscaled (no peer is contacted). Run with
    /// `cargo test -p gander-win -- --ignored live_`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs a running local tailscaled"]
    fn live_pipe_status_and_loopback_whois() {
        let pipe = LocalApiPipe::default();
        let status = pipe.status().expect("status over the pipe");
        assert_eq!(status.backend_state, "Running");
        assert_eq!(
            pipe.whois("127.0.0.1:1".parse().unwrap()).unwrap(),
            WhoIsAnswer::NotFound
        );
        let me = status.self_addresses[0];
        assert!(matches!(
            pipe.whois(SocketAddr::new(me, 1)).unwrap(),
            WhoIsAnswer::Found(_)
        ));
        pipe.shields_up().expect("prefs over the pipe");
        let cli = TailscaleCli::locate().expect("tailscale CLI");
        assert_eq!(
            cli.whois("127.0.0.1:1".parse().unwrap()).unwrap(),
            WhoIsAnswer::NotFound
        );
        assert!(matches!(
            cli.whois(SocketAddr::new(me, 1)).unwrap(),
            WhoIsAnswer::Found(_)
        ));
    }

    /// Serves canned LocalAPI answers on a unix socket; returns the socket path and the requests
    /// seen (first line plus `Host`).
    #[cfg(target_os = "linux")]
    fn fake_localapi(
        name: &str,
        answers: Vec<&'static str>,
    ) -> (PathBuf, std::thread::JoinHandle<Vec<String>>) {
        use std::io::BufRead as _;
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("gander-ts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("tailscaled.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let handle = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for answer in answers {
                let (mut conn, _) = listener.accept().unwrap();
                let mut reader = std::io::BufReader::new(conn.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut host = String::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some(h) = line.strip_prefix("Host: ") {
                        host = h.trim().to_owned();
                    }
                }
                seen.push(format!("{} {host}", first.trim()));
                conn.write_all(answer.as_bytes()).unwrap();
            }
            let _ = std::fs::remove_dir_all(&dir);
            seen
        });
        (sock, handle)
    }

    /// A status answer shaped like tailscaled 1.104's (chunked, as measured), addresses
    /// replaced by documentation values.
    #[cfg(target_os = "linux")]
    const STATUS_CHUNKED: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n\
        61\r\n{\"BackendState\":\"Running\",\"Self\":{\"DNSName\":\"box.example.ts.net.\",\"TailscaleIPs\":[\"100.64.0.1\"]}}\r\n0\r\n\r\n";

    #[cfg(target_os = "linux")]
    #[test]
    fn socket_backend_speaks_localapi_http() {
        let status_body = r#"{"BackendState":"Running","Self":{"DNSName":"box.example.ts.net.","TailscaleIPs":["100.64.0.1"]}}"#;
        assert_eq!(status_body.len(), 0x61, "fixture chunk length");
        let (sock, server) = fake_localapi(
            "http",
            vec![
                STATUS_CHUNKED,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found",
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 6\r\nConnection: close\r\n\r\ndenied",
            ],
        );
        let api = LocalApiSocket::with_socket(&sock);
        let status = api.status().expect("status");
        assert_eq!(status.backend_state, "Running");
        assert_eq!(status.self_dns_name.as_deref(), Some("box.example.ts.net"));
        assert_eq!(
            status.self_addresses,
            vec!["100.64.0.1".parse::<std::net::IpAddr>().unwrap()]
        );
        assert_eq!(
            api.whois("192.0.2.1:1".parse().unwrap()).unwrap(),
            WhoIsAnswer::NotFound
        );
        let err = api.shields_up().unwrap_err();
        assert!(err.to_string().contains("403"), "{err}");
        let seen = server.join().unwrap();
        assert_eq!(seen.len(), 3);
        assert!(
            seen[0].starts_with("GET /localapi/v0/status HTTP/1.1 local-tailscaled.sock"),
            "{seen:?}"
        );
        assert!(
            seen[1].starts_with("GET /localapi/v0/whois?addr=192.0.2.1"),
            "{seen:?}"
        );
        assert!(seen[2].starts_with("GET /localapi/v0/prefs"), "{seen:?}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn missing_socket_is_unavailable() {
        let api = LocalApiSocket::with_socket("/nonexistent/gander/tailscaled.sock");
        let err = api.status().unwrap_err();
        assert!(matches!(err, TailscaleError::Unavailable(_)), "{err}");
        // The fallback then asks the CLI (here: none).
        let fb = Fallback::new(api, CliOrNone::None(NoTailscale));
        assert!(matches!(fb.status(), Err(TailscaleError::Unavailable(_))));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn silent_daemon_times_out() {
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("gander-ts-{}-silent", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("tailscaled.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let hold = std::thread::spawn(move || listener.accept().map(|(c, _)| c));
        let mut api = LocalApiSocket::with_socket(&sock);
        api.timeout = Duration::from_millis(200);
        let t0 = std::time::Instant::now();
        let err = api.status().unwrap_err();
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        assert!(err.to_string().contains("timed out"), "{err}");
        drop(hold.join());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Live check against the local tailscaled (no peer is contacted): status, loopback whois,
    /// a whois of this node's own tailnet address, over the socket and the CLI. Prints no
    /// addresses or keys. `cargo test -p gander-win -- --ignored live_ --nocapture`
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs a running local tailscaled"]
    fn live_socket_status_and_whois() {
        let api = LocalApiSocket::default();
        let status = api.status().expect("status over the socket");
        assert_eq!(status.backend_state, "Running");
        eprintln!(
            "LocalAPI socket: Running, {} self addresses, {} peers",
            status.self_addresses.len(),
            status.peers.len()
        );
        assert_eq!(
            api.whois("127.0.0.1:1".parse().unwrap()).unwrap(),
            WhoIsAnswer::NotFound
        );
        let me = status.self_addresses[0];
        let found = api.whois(SocketAddr::new(me, 1)).unwrap();
        assert!(matches!(found, WhoIsAnswer::Found(_)), "{found:?}");
        match api.shields_up() {
            Ok(v) => eprintln!("LocalAPI prefs readable: shields_up={v}"),
            Err(e) => eprintln!("LocalAPI prefs not readable unprivileged: {e}"),
        }
        let cli = TailscaleCli::locate().expect("tailscale CLI");
        assert_eq!(
            cli.whois("127.0.0.1:1".parse().unwrap()).unwrap(),
            WhoIsAnswer::NotFound
        );
        assert!(matches!(
            cli.whois(SocketAddr::new(me, 1)).unwrap(),
            WhoIsAnswer::Found(_)
        ));
        assert_eq!(cli.status().unwrap().backend_state, "Running");
        let sys = system_tailscale();
        assert!(matches!(
            sys.whois(SocketAddr::new(me, 1)).unwrap(),
            WhoIsAnswer::Found(_)
        ));
    }
}
