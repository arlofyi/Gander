// SPDX-License-Identifier: Apache-2.0
//! The search index on Linux (ADR-0009 #12): there is none that Gander relies on.
//!
//! The Windows module talks to the Windows Search service; Linux desktops have no equivalent
//! that is always present (GNOME's LocalSearch/Tracker is optional, may index nothing under a
//! share, and is not a trust boundary Gander wants to add). So [`IndexSession::open`] always
//! fails with an [`IndexError`], exactly like a stopped Windows Search service, and the host's
//! search route answers every query from its bounded walk of the share (`via: "walk"`, the
//! same limits as the Windows fallback). Shares are never advertised as `search: "indexed"`.
//!
//! The types mirror the Windows module so the host compiles unchanged; an [`IndexSession`]
//! cannot be constructed, so its methods are unreachable.

use std::convert::Infallible;
use std::ops::ControlFlow;

use gander_core::search::IndexScope;

/// A failure talking to the indexer. On Linux: always "no index".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("search index: {stage} failed: {detail}")]
pub struct IndexError {
    /// The step that failed.
    pub stage: &'static str,
    /// Why.
    pub detail: String,
}

/// How far behind the indexer is (never available on Linux).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Backlog {
    /// Items queued for incremental indexing.
    pub incremental: i32,
    /// Items queued from change notifications.
    pub notifications: i32,
    /// Items queued at high priority.
    pub high_priority: i32,
}

impl Backlog {
    /// Whether the indexer is still working through items it has to crawl.
    pub fn is_catching_up(&self) -> bool {
        self.incremental > 0 || self.high_priority > 0
    }
}

/// How a query ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryEnd {
    /// Rows consumed after the skipped ones.
    pub consumed: u64,
    /// The visitor refused a row, so the rowset has at least one more.
    pub stopped: bool,
}

/// An open connection to a search index. Cannot exist on Linux.
#[derive(Debug)]
pub struct IndexSession {
    never: Infallible,
}

impl IndexSession {
    /// Always fails: Linux has no search index the host uses; the caller falls back to the walk.
    pub fn open() -> Result<Self, IndexError> {
        Err(IndexError {
            stage: "open the index",
            detail: "no search index on Linux; the bounded walk answers".to_owned(),
        })
    }

    /// Unreachable (no session exists).
    pub fn is_in_scope(&self, _dir: &IndexScope) -> Result<bool, IndexError> {
        match self.never {}
    }

    /// Unreachable (no session exists).
    pub fn backlog(&self) -> Option<Backlog> {
        match self.never {}
    }

    /// Unreachable (no session exists).
    pub fn query(
        &self,
        _sql: &str,
        _skip: u64,
        _visit: &mut dyn FnMut(&str) -> ControlFlow<()>,
    ) -> Result<QueryEnd, IndexError> {
        match self.never {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_reports_unavailable_so_the_host_walks() {
        let e = IndexSession::open().unwrap_err();
        assert!(e.to_string().contains("no search index"));
        assert!(!Backlog::default().is_catching_up());
    }
}
