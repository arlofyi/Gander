// SPDX-License-Identifier: Apache-2.0
//! Linux: running a converter (`pdftoppm`, `pdfinfo`, the GStreamer thumbnailers) from the
//! worker.
//!
//! The converter inherits the worker's containment: its process group (the host kills the whole
//! group after the job), its resource limits, `no_new_privs` and its clean environment. It also
//! dies with the worker (`PR_SET_PDEATHSIG`). It gets no path from the share: the document
//! arrives on its stdin, or as the worker's own read-only descriptor 3 (`/proc/self/fd/3`) when
//! the converter must seek. Its stdout is read into a capped buffer, its stderr into a short
//! diagnostic string that is used for classification only and never printed whole.

use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitStatus, Stdio};

use crate::{Failure, Rendered};

/// The worker's descriptor of the file (`gander_win::render::worker::WORKER_FD`).
pub const FILE_FD: i32 = 3;

/// What a converter produced.
#[derive(Debug)]
pub struct ToolOutput {
    /// Its exit status.
    pub status: ExitStatus,
    /// Its stdout, at most the cap.
    pub stdout: Vec<u8>,
    /// More stdout arrived than the cap.
    pub overflow: bool,
    /// The first few KiB of its stderr.
    pub stderr: String,
}

/// How the converter receives the document.
#[derive(Debug, Clone, Copy)]
pub enum Input<'a> {
    /// These bytes on stdin.
    Stdin(&'a [u8]),
    /// The worker's descriptor 3, kept open across `exec` (stdin is empty).
    FileFd,
}

/// Runs `program` with `args`. A converter that is not installed is "unsupported" (exit 2), as a
/// missing codec is on Windows.
pub fn run(
    program: &str,
    args: &[String],
    input: Input<'_>,
    max_stdout: usize,
) -> Rendered<ToolOutput> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(match input {
            Input::Stdin(_) => Stdio::piped(),
            Input::FileFd => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let keep_fd = matches!(input, Input::FileFd);
    // SAFETY: only async-signal-safe calls (prctl, fcntl) between fork and exec.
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
                return Err(std::io::Error::last_os_error());
            }
            if keep_fd && libc::fcntl(FILE_FD, libc::F_SETFD, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Failure::Unsupported(format!("{program} is not installed"))
        } else {
            Failure::Decode(format!("cannot start {program}: {e}"))
        }
    })?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (status, out, err) = std::thread::scope(|s| {
        if let (Some(mut pipe), Input::Stdin(bytes)) = (stdin, input) {
            s.spawn(move || {
                // A converter that stops reading (bad file) closes the pipe; its exit says why.
                let _ = pipe.write_all(bytes);
            });
        }
        let out = s.spawn(move || capped(stdout, max_stdout));
        let err = s.spawn(move || capped(stderr, 4 * 1024));
        let status = child.wait();
        (
            status,
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        )
    });
    let status = status.map_err(Failure::decode)?;
    Ok(ToolOutput {
        status,
        stdout: out.0,
        overflow: out.1,
        stderr: String::from_utf8_lossy(&err.0).into_owned(),
    })
}

/// Reads to EOF keeping at most `cap` bytes.
fn capped(src: Option<impl Read>, cap: usize) -> (Vec<u8>, bool) {
    let Some(mut src) = src else {
        return (Vec::new(), false);
    };
    let mut kept = Vec::new();
    let mut overflow = false;
    let mut buf = [0u8; 64 * 1024];
    loop {
        match src.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let room = cap.saturating_sub(kept.len());
                overflow |= n > room;
                kept.extend_from_slice(&buf[..n.min(room)]);
            }
        }
    }
    (kept, overflow)
}

/// Whether bytes start like a PNG.
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_converter_is_unsupported() {
        let r = run("gander-no-such-converter", &[], Input::Stdin(b""), 1024);
        assert!(matches!(r, Err(Failure::Unsupported(_))), "{r:?}");
    }

    #[test]
    fn stdin_goes_in_and_stdout_is_capped() {
        let out = run("cat", &[], Input::Stdin(b"hello world"), 5).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, b"hello");
        assert!(out.overflow);
    }
}
