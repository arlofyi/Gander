// SPDX-License-Identifier: Apache-2.0
//! Content identity of an open file on Linux (device, inode, size, last-write time) and the
//! shell thumbnail-provider lookup, which has no Linux counterpart (ADR-0009 #11).
//!
//! The fields map onto [`FileIdentity`] as: `volume` = `st_dev` (major << 32 | minor), `file_id`
//! = `st_ino`, `size` = `st_size`, `mtime` = `st_mtime` in nanoseconds since the Unix epoch.
//! `st_ctime` is deliberately NOT part of the key: Linux updates the inode change time on a
//! rename, and the cache key must survive a move or rename (the same contract as Windows, whose
//! file id and last-write time do not change on rename). A write changes size or mtime.

use std::fs::File;
use std::io;

use rustix::fs::{AtFlags, FileType, StatxFlags};

use super::cache::FileIdentity;

/// Reads the identity of an open file. Moving or renaming the file keeps it; writing to it
/// changes size or last-write time.
pub fn file_identity(file: &File) -> io::Result<FileIdentity> {
    let st = rustix::fs::statx(
        file,
        "",
        AtFlags::EMPTY_PATH,
        StatxFlags::TYPE | StatxFlags::INO | StatxFlags::SIZE | StatxFlags::MTIME,
    )?;
    if FileType::from_raw_mode(u32::from(st.stx_mode)) == FileType::Directory {
        return Err(io::Error::new(
            io::ErrorKind::IsADirectory,
            "thumbnails are for files",
        ));
    }
    let mtime_ns = st
        .stx_mtime
        .tv_sec
        .saturating_mul(1_000_000_000)
        .saturating_add(i64::from(st.stx_mtime.tv_nsec));
    Ok(FileIdentity {
        volume: (u64::from(st.stx_dev_major) << 32) | u64::from(st.stx_dev_minor),
        file_id: u128::from(st.stx_ino),
        size: st.stx_size,
        mtime: mtime_ns,
    })
}

/// Linux has no shell thumbnail providers: only the built-in renderers make thumbnails.
pub fn has_shell_thumbnail_provider(_ext: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_survives_rename_and_changes_on_write() {
        let dir = std::env::temp_dir().join(format!("gander-identity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.bin");
        std::fs::write(&a, b"hello").unwrap();
        let before = file_identity(&File::open(&a).unwrap()).unwrap();
        let b = dir.join("b.bin");
        std::fs::rename(&a, &b).unwrap();
        let renamed = file_identity(&File::open(&b).unwrap()).unwrap();
        assert_eq!(before, renamed);
        std::fs::write(&b, b"hello, world").unwrap();
        let written = file_identity(&File::open(&b).unwrap()).unwrap();
        assert_ne!(before, written);
        // Same size, new content: the nanosecond mtime still changes.
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(&b, b"HELLO, WORLD").unwrap();
        let same_size = file_identity(&File::open(&b).unwrap()).unwrap();
        assert_ne!(written, same_size);
        assert!(file_identity(&File::open(&dir).unwrap()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_shell_providers() {
        assert!(!has_shell_thumbnail_provider("psd"));
    }
}
