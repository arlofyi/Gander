// SPDX-License-Identifier: Apache-2.0
//! TEMPORARY stand-in for `thumbs::identity` on Linux, so the render worker's branch builds and
//! tests on its own. Worker "fs" owns the real Linux `thumbs/identity.rs`; when both branches
//! merge, delete this file and its `#[path]` declaration in `thumbs/mod.rs`.

use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;

use super::cache::FileIdentity;

/// Device, inode, size and modification time (nanoseconds since the epoch) of an open file.
pub fn file_identity(file: &File) -> io::Result<FileIdentity> {
    let m = file.metadata()?;
    Ok(FileIdentity {
        volume: m.dev(),
        file_id: u128::from(m.ino()),
        size: m.size(),
        mtime: m.mtime().saturating_mul(1_000_000_000) + m.mtime_nsec(),
    })
}

/// Linux has no shell thumbnail providers.
pub fn has_shell_thumbnail_provider(_ext: &str) -> bool {
    false
}
