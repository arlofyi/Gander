// SPDX-License-Identifier: Apache-2.0
//! Launching one `gander-render` job in a contained worker process (ADR-0007, renderer spec
//! "Worker protocol").
//!
//! The caps, the configuration and the outcome mapping are the same on every platform; how the
//! worker is contained is not:
//!
//! - Windows ([`windows`]): a job object (memory, CPU time, one process, UI restrictions), low
//!   integrity, the file handle duplicated read-only into the suspended worker.
//! - Linux ([`linux`], ADR-0009 #11): its own process group, `setrlimit` caps, no new privileges,
//!   killed with the host (`PR_SET_PDEATHSIG`), the file descriptor passed read-only as fd 3, and
//!   the whole group killed at the wall-clock timeout and after every job.
//!
//! Either way the worker never receives a path: only an open file and the job on stdin.

use std::io::{self, Read};
use std::path::PathBuf;
use std::time::Duration;

use super::job::{EXIT_BAD_JOB, EXIT_DECODER_ERROR, EXIT_OK, EXIT_TIMEOUT, EXIT_UNSUPPORTED};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{WORKER_FD, run_job};
#[cfg(windows)]
pub use windows::{WORKER_FILE_ACCESS, run_job};

/// File name of the worker executable, expected next to the host executable.
#[cfg(windows)]
pub const WORKER_EXE_NAME: &str = "gander-render.exe";
/// File name of the worker executable, expected next to the host executable.
#[cfg(not(windows))]
pub const WORKER_EXE_NAME: &str = "gander-render";

/// Resource caps for one worker process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerLimits {
    /// Memory cap of the worker process. Spec: 512 MiB. Windows: committed memory (job object).
    /// Linux: `RLIMIT_DATA` (private writable memory, the closest match) with `RLIMIT_AS` as a
    /// backstop, inherited by the converters the worker starts.
    pub memory_bytes: usize,
    /// CPU time cap. Spec: 20 s. Windows: user time (job object, polled by the host). Linux:
    /// `RLIMIT_CPU` (user + system time), per process.
    pub cpu_time: Duration,
    /// Wall-clock cap enforced by the host; the job is terminated with exit code 3 after it.
    pub wall_timeout: Duration,
    /// Largest stdout the host accepts; more is a failure ([`WorkerOutcome::OutputTooLarge`]).
    pub max_output_bytes: usize,
    /// Run the worker with a low-integrity copy of the host token (spec default). Office COM
    /// jobs (WP-16) need medium integrity and set this to `false`; they stay in the job object.
    /// Windows only: Linux has no integrity levels and applies the same caps to every job.
    pub low_integrity: bool,
}

impl Default for WorkerLimits {
    fn default() -> Self {
        Self {
            memory_bytes: 512 * 1024 * 1024,
            cpu_time: Duration::from_secs(20),
            wall_timeout: Duration::from_secs(30),
            max_output_bytes: 32 * 1024 * 1024,
            low_integrity: true,
        }
    }
}

/// Where the worker lives and how it is capped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerConfig {
    /// Absolute path of the worker executable ([`WORKER_EXE_NAME`]).
    pub exe: PathBuf,
    /// Caps applied to every job.
    pub limits: WorkerLimits,
}

impl WorkerConfig {
    /// The worker next to the running executable, default limits.
    pub fn beside_current_exe() -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "executable has no parent"))?;
        Ok(Self::new(dir.join(WORKER_EXE_NAME)))
    }

    /// A config for the given worker executable with default limits.
    pub fn new(exe: impl Into<PathBuf>) -> Self {
        Self {
            exe: exe.into(),
            limits: WorkerLimits::default(),
        }
    }
}

/// How a worker run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerOutcome {
    /// Exit 0; the bytes are the encoded image.
    Ok(Vec<u8>),
    /// Exit 2: no renderer, no embedded thumbnail, icon only, encrypted document.
    Unsupported,
    /// Exit 3, the host's wall-clock kill, or the CPU time cap.
    TimedOut,
    /// Exit 4: the decoder rejected the file.
    DecoderError,
    /// Exit 1: the worker refused the job description (a host bug).
    BadJob,
    /// Any other exit status: crash, abort, out of memory under the cap. On Linux a worker
    /// killed by signal `n` reports `128 + n`, as a shell does.
    Crashed(u32),
    /// Exit 0 but more output than [`WorkerLimits::max_output_bytes`].
    OutputTooLarge,
}

impl WorkerOutcome {
    /// Maps an exit status (plus whether the host killed it, and the CPU time it used) to an
    /// outcome. `stdout` is only kept for a successful exit.
    pub fn from_exit(
        exit_code: u32,
        killed_by_host: bool,
        cpu_cap_hit: bool,
        stdout: Vec<u8>,
        overflow: bool,
    ) -> Self {
        if killed_by_host {
            return WorkerOutcome::TimedOut;
        }
        match exit_code {
            EXIT_OK if overflow => WorkerOutcome::OutputTooLarge,
            EXIT_OK => WorkerOutcome::Ok(stdout),
            EXIT_UNSUPPORTED => WorkerOutcome::Unsupported,
            EXIT_TIMEOUT => WorkerOutcome::TimedOut,
            EXIT_DECODER_ERROR => WorkerOutcome::DecoderError,
            EXIT_BAD_JOB => WorkerOutcome::BadJob,
            _ if cpu_cap_hit => WorkerOutcome::TimedOut,
            other => WorkerOutcome::Crashed(other),
        }
    }
}

/// Everything known about one finished worker run.
#[derive(Debug, Clone)]
pub struct WorkerReport {
    /// The interpreted result.
    pub outcome: WorkerOutcome,
    /// The raw process exit status (Linux: `128 + signal` for a signal).
    pub exit_code: u32,
    /// Peak memory of the worker: committed memory recorded by the job object (Windows), the
    /// peak resident set of the worker and the converters it waited for (Linux).
    pub peak_memory_bytes: usize,
    /// CPU time the worker consumed (Windows: user mode; Linux: user mode, from `wait4`).
    pub user_time: Duration,
    /// Wall-clock time from spawn to exit.
    pub elapsed: Duration,
    /// First few KiB of the worker's stderr (diagnostics only; never file contents).
    pub stderr: String,
}

/// Reads `src` to EOF, keeping at most `cap` bytes; returns the bytes and whether more arrived.
/// Keeps draining past the cap so the worker never blocks on a full pipe.
fn drain(mut src: impl Read, cap: usize) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let mut overflow = false;
    let mut buf = [0u8; 64 * 1024];
    loop {
        match src.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let room = cap.saturating_sub(kept.len());
                if n > room {
                    overflow = true;
                }
                kept.extend_from_slice(&buf[..n.min(room)]);
            }
        }
    }
    (kept, overflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_map_to_outcomes() {
        let ok = WorkerOutcome::from_exit(0, false, false, vec![1, 2], false);
        assert_eq!(ok, WorkerOutcome::Ok(vec![1, 2]));
        assert_eq!(
            WorkerOutcome::from_exit(0, false, false, vec![], true),
            WorkerOutcome::OutputTooLarge
        );
        assert_eq!(
            WorkerOutcome::from_exit(2, false, false, vec![], false),
            WorkerOutcome::Unsupported
        );
        assert_eq!(
            WorkerOutcome::from_exit(3, false, false, vec![], false),
            WorkerOutcome::TimedOut
        );
        assert_eq!(
            WorkerOutcome::from_exit(4, false, false, vec![], false),
            WorkerOutcome::DecoderError
        );
        assert_eq!(
            WorkerOutcome::from_exit(0xC000_0409, false, true, vec![], false),
            WorkerOutcome::TimedOut
        );
        assert_eq!(
            WorkerOutcome::from_exit(0xC000_0409, false, false, vec![], false),
            WorkerOutcome::Crashed(0xC000_0409)
        );
        assert_eq!(
            WorkerOutcome::from_exit(0, true, false, vec![9], false),
            WorkerOutcome::TimedOut
        );
    }

    #[test]
    fn drain_keeps_the_cap_and_reports_overflow() {
        let (kept, over) = drain(&b"abcdef"[..], 4);
        assert_eq!((kept.as_slice(), over), (&b"abcd"[..], true));
        let (kept, over) = drain(&b"ab"[..], 4);
        assert_eq!((kept.as_slice(), over), (&b"ab"[..], false));
    }
}
