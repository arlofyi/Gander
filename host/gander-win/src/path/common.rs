// SPDX-License-Identifier: Apache-2.0
//! Listing result types shared by the Windows and Linux resolvers.

use std::io;

use gander_core::path::{CursorError, ListPage, ListedEntry};

/// All listable entries of one directory, before sorting and paging.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Enumerated {
    /// Kept entries, in enumeration order (at most [`gander_core::path::MAX_LIST_ENTRIES`]).
    pub entries: Vec<ListedEntry>,
    /// More than [`gander_core::path::MAX_LIST_ENTRIES`] entries were listable.
    pub truncated: bool,
    /// Entries omitted because their names cannot be represented in UTF-8 (unpaired UTF-16
    /// surrogates on Windows, bytes that are not UTF-8 on Linux).
    pub unlistable: u64,
}

/// One page of a listing plus the directory-level flags of `ListResponse`.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    /// Entries of this page and the next cursor.
    pub page: ListPage,
    /// See [`Enumerated::truncated`].
    pub truncated: bool,
    /// See [`Enumerated::unlistable`].
    pub unlistable: u64,
}

/// Listing failure.
#[derive(Debug, thiserror::Error)]
pub enum ListError {
    /// The resolved item is a file (sent as `bad_path`).
    #[error("not a directory")]
    NotADirectory,
    /// The cursor is invalid (sent as `bad_request`).
    #[error(transparent)]
    Cursor(#[from] CursorError),
    /// Enumeration failed (sent as `internal`).
    #[error("directory enumeration failed: {0}")]
    Io(#[from] io::Error),
}
