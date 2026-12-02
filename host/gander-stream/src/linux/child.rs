// SPDX-License-Identifier: Apache-2.0
//! Running `gst-launch-1.0` children: no shell (the pipeline is an argument vector), a fixed
//! program path, the PipeWire connection as fd 3, the data on a pipe as fd 4, `stdout` for
//! `-v` caps messages, `stderr` kept (last 2 KiB) for the error report, `PR_SET_PDEATHSIG` so a
//! child never outlives the thread that started it.

use std::fs::File;
use std::io::{BufRead as _, BufReader, Read as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd, RawFd};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The `gst-launch-1.0` program, from the fixed search path (never the host's `PATH`).
pub fn gst_launch() -> Option<PathBuf> {
    gander_win::assoc::resolve_program("gst-launch-1.0", None)
}

/// `gst-inspect-1.0`, likewise.
pub fn gst_inspect() -> Option<PathBuf> {
    gander_win::assoc::resolve_program("gst-inspect-1.0", None)
}

/// `pw-dump`, likewise.
pub fn pw_dump() -> Option<PathBuf> {
    gander_win::assoc::resolve_program("pw-dump", None)
}

/// A copy of `fd` numbered 10 or higher, close-on-exec (so the `dup2` to 3 and 4 in the child
/// cannot clobber it).
fn high(fd: RawFd) -> std::io::Result<OwnedFd> {
    // SAFETY: plain fcntl on a descriptor we own; the result is a new descriptor we own.
    let n = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 10) };
    if n < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `n` was just returned by fcntl and is owned by nobody else.
    Ok(unsafe { OwnedFd::from_raw_fd(n) })
}

fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: `fds` has room for the two descriptors.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: both were just created and are owned by nobody else.
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

/// A running child.
#[derive(Debug)]
pub struct GstChild {
    child: Child,
    /// The data pipe (fd 4 in the child).
    pub data: Option<File>,
    /// `stdout` (the `-v` messages), when asked for.
    pub stdout: Option<ChildStdout>,
    stderr: Arc<Mutex<String>>,
    /// When it started.
    pub started: Instant,
}

impl GstChild {
    /// Starts `gst-launch-1.0 <args>` with `fd3` as descriptor 3 (if any) and a data pipe as 4.
    pub fn spawn(
        program: &Path,
        args: &[String],
        fd3: Option<OwnedFd>,
        verbose: bool,
    ) -> std::io::Result<Self> {
        let (data_r, data_w) = pipe()?;
        let data_w = high(data_w.as_raw_fd())?;
        let fd3 = fd3.map(|f| high(f.as_raw_fd())).transpose()?;
        let w = data_w.as_raw_fd();
        let three = fd3.as_ref().map(|f| f.as_raw_fd());
        let mut c = Command::new(program);
        c.args(args)
            .stdin(Stdio::null())
            .stdout(if verbose {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stderr(Stdio::piped());
        // SAFETY: only async-signal-safe calls (dup2, prctl) on descriptors that stay open in
        // the parent until spawn returns.
        unsafe {
            c.pre_exec(move || {
                if let Some(t) = three
                    && libc::dup2(t, 3) < 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::dup2(w, 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                libc::prctl(
                    libc::PR_SET_PDEATHSIG,
                    libc::SIGKILL as libc::c_ulong,
                    0,
                    0,
                    0,
                );
                Ok(())
            });
        }
        let mut child = c.spawn()?;
        drop(data_w);
        drop(fd3);
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(mut e) = child.stderr.take() {
            let tail = Arc::clone(&stderr);
            let _ = std::thread::Builder::new()
                .name("gander-gst-stderr".into())
                .spawn(move || {
                    let mut buf = [0u8; 1024];
                    while let Ok(n) = e.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                        t.push_str(&String::from_utf8_lossy(&buf[..n]));
                        if t.len() > 2048 {
                            let cut = t.len() - 2048;
                            let cut = (cut..t.len()).find(|&i| t.is_char_boundary(i)).unwrap_or(0);
                            t.drain(..cut);
                        }
                    }
                });
        }
        Ok(Self {
            stdout: child.stdout.take(),
            child,
            data: Some(File::from(data_r)),
            stderr,
            started: Instant::now(),
        })
    }

    /// The last lines the child wrote to stderr (no file content ever goes there).
    pub fn stderr_tail(&self) -> String {
        self.stderr
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .trim()
            .lines()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// Process id.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Exited already.
    pub fn exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// Kills and reaps it.
    pub fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for GstChild {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Reads `stdout` lines and calls `f` for every `caps = video/x-raw ...` line of the element
/// named `src` with the width and height.
pub fn watch_caps(stdout: ChildStdout, f: impl Fn(u32, u32) + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("gander-gst-caps".into())
        .spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Some(wh) = parse_caps_line(&line) {
                    f(wh.0, wh.1);
                }
            }
        });
}

/// Width and height from a `gst-launch-1.0 -v` caps line of the source element `src`.
pub fn parse_caps_line(line: &str) -> Option<(u32, u32)> {
    let caps = line.split_once(":src.GstPad:src: caps = ")?.1;
    if !caps.starts_with("video/x-raw") {
        return None;
    }
    let field = |name: &str| -> Option<u32> {
        let at = caps.find(&format!("{name}=(int)"))? + name.len() + 6;
        caps[at..]
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    };
    Some((field("width")?, field("height")?))
}

/// Runs a short pipeline to see whether it works (exit 0 within `timeout`).
pub fn pipeline_works(args: &[&str], timeout: Duration) -> bool {
    let Some(p) = gst_launch() else { return false };
    let Ok(mut c) = Command::new(p)
        .arg("-q")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let end = Instant::now() + timeout;
    loop {
        match c.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return false;
            }
        }
    }
}

/// Whether the VA-API H.264 encoder (`vah264enc`) is installed and encodes (checked once).
pub fn va_available() -> bool {
    static VA: OnceLock<bool> = OnceLock::new();
    *VA.get_or_init(|| {
        pipeline_works(
            &[
                "videotestsrc",
                "num-buffers=3",
                "!",
                "video/x-raw,width=320,height=240",
                "!",
                "videoconvert",
                "!",
                "video/x-raw,format=NV12",
                "!",
                "vah264enc",
                "!",
                "fakesink",
            ],
            Duration::from_secs(5),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_lines_are_parsed_for_the_source_only() {
        let l = "/GstPipeline:pipeline0/GstPipeWireSrc:src.GstPad:src: caps = video/x-raw, format=(string)BGRx, width=(int)1280, height=(int)721, framerate=(fraction)0/1";
        assert_eq!(parse_caps_line(l), Some((1280, 721)));
        let other = "/GstPipeline:pipeline0/GstVideoScale:videoscale0.GstPad:src: caps = video/x-raw, width=(int)10, height=(int)10";
        assert_eq!(parse_caps_line(other), None);
        assert_eq!(parse_caps_line("nothing"), None);
    }

    #[test]
    fn tools_are_found_on_the_fixed_path() {
        // The machine this port targets has GStreamer's tools installed (ADR-0009).
        assert!(gst_launch().is_some_and(|p| p.is_absolute()));
    }
}
