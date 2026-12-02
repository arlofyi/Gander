// SPDX-License-Identifier: Apache-2.0
//! Out-of-process rendering: the job description shared with `gander-render` ([`job`]) and the
//! spawner that runs one job in a contained worker ([`worker`]: a job object on Windows, a
//! process group with resource limits on Linux).
//!
//! The host process never decodes untrusted bytes itself (security.md, item 11): every
//! thumbnail, preview and metadata read is a [`job::RenderJob`] executed by a fresh worker.

pub mod job;
#[cfg(any(windows, target_os = "linux"))]
pub mod worker;
