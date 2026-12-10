// SPDX-License-Identifier: Apache-2.0
//! Thin wrappers over the Linux calls the path resolver needs (`openat2`, `statx`, `getdents64`,
//! `/proc/self/fd`). `mod.rs` holds the policy. There is no `unsafe` here: rustix wraps every call.

use std::ffi::OsString;
use std::io;
use std::mem::MaybeUninit;
use std::ops::ControlFlow;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use rustix::fs::{
    AtFlags, FileType, Mode, OFlags, RawDir, ResolveFlags, Statx, StatxAttributes, StatxFlags,
};
use rustix::io::Errno;

/// Every per-segment open: never leave the parent (`BENEATH`), never follow a symlink anywhere
/// (`NO_SYMLINKS`, which includes the last component), never a `/proc` magic link, never cross
/// into another mount (a bind or mount point inside the share is the Linux junction).
pub(super) const RESOLVE: ResolveFlags = ResolveFlags::BENEATH
    .union(ResolveFlags::NO_SYMLINKS)
    .union(ResolveFlags::NO_MAGICLINKS)
    .union(ResolveFlags::NO_XDEV);

/// How many times an `openat2` that reports `EAGAIN` (a concurrent rename raced the lookup) is
/// retried before giving up.
const EAGAIN_RETRIES: usize = 4;

fn openat2_retry(parent: BorrowedFd<'_>, name: &str, flags: OFlags) -> Result<OwnedFd, Errno> {
    let mut tries = 0;
    loop {
        match rustix::fs::openat2(parent, name, flags, Mode::empty(), RESOLVE) {
            Err(Errno::AGAIN) if tries < EAGAIN_RETRIES => tries += 1,
            other => return other,
        }
    }
}

/// Step 6a, first half: an `O_PATH` handle to the child `name` of `parent`. `O_PATH` opens no
/// file (no side effect for a device or FIFO, no read permission needed); `O_NOFOLLOW` together
/// with `RESOLVE_NO_SYMLINKS` makes a symlink come back as a handle to the link itself, so the
/// caller sees it with [`stat`] and refuses it as `reparse_point`.
pub(super) fn open_path(parent: BorrowedFd<'_>, name: &str) -> Result<OwnedFd, Errno> {
    openat2_retry(
        parent,
        name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
    )
}

/// Step 6a, second half: a readable handle to the child `name` that the `O_PATH` walk found to be
/// a directory (`dir == true`) or a regular file. `O_NONBLOCK` keeps a FIFO swapped in since the
/// first open from blocking; the caller compares the inode with the first open.
pub(super) fn open_readable(
    parent: BorrowedFd<'_>,
    name: &str,
    dir: bool,
) -> Result<OwnedFd, Errno> {
    let mut flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NOCTTY;
    if dir {
        flags |= OFlags::DIRECTORY;
    } else {
        flags |= OFlags::NONBLOCK;
    }
    let fd = openat2_retry(parent, name, flags)?;
    if !dir {
        // Regular file reads never block; drop the flag so the File behaves as usual.
        let fl = rustix::fs::fcntl_getfl(&fd)?;
        rustix::fs::fcntl_setfl(&fd, fl - OFlags::NONBLOCK)?;
    }
    Ok(fd)
}

/// A new readable directory handle to the directory `dir` refers to (`openat(dir, ".")`): no
/// name is looked up, so it is the very same directory. Used for the share root and for each
/// enumeration (own file offset, so concurrent listings do not disturb each other).
pub(super) fn reopen_dir(dir: BorrowedFd<'_>) -> io::Result<OwnedFd> {
    Ok(rustix::fs::openat(
        dir,
        ".",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?)
}

/// Opens the share root BY PATH (the only path-based open), following a root that is itself a
/// symlink: the spec resolves the root once, at share creation and at startup.
pub(super) fn open_root(path: &Path) -> io::Result<OwnedFd> {
    Ok(rustix::fs::open(
        path,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?)
}

const STATX_MASK: StatxFlags = StatxFlags::BASIC_STATS.union(StatxFlags::BTIME);

/// `statx` of the open handle itself (`AT_EMPTY_PATH`).
pub(super) fn stat(fd: BorrowedFd<'_>) -> io::Result<Statx> {
    Ok(rustix::fs::statx(
        fd,
        "",
        AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW,
        STATX_MASK,
    )?)
}

/// `statx` of the entry `name` of the directory `dir`, never following a link or triggering an
/// automount.
pub(super) fn stat_at(dir: BorrowedFd<'_>, name: &std::ffi::CStr) -> io::Result<Statx> {
    Ok(rustix::fs::statx(
        dir,
        name,
        AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT,
        STATX_MASK,
    )?)
}

/// The file type in `stx_mode`.
pub(super) fn file_type(st: &Statx) -> FileType {
    FileType::from_raw_mode(u32::from(st.stx_mode))
}

/// Whether the item is the root of a mount (a bind mount or mount point inside a directory).
pub(super) fn is_mount_root(st: &Statx) -> bool {
    st.stx_attributes_mask.contains(StatxAttributes::MOUNT_ROOT)
        && st.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
}

/// Whether the item is fscrypt-encrypted (the Linux counterpart of the EFS flag).
pub(super) fn is_encrypted(st: &Statx) -> bool {
    st.stx_attributes_mask.contains(StatxAttributes::ENCRYPTED)
        && st.stx_attributes.contains(StatxAttributes::ENCRYPTED)
}

/// The path the kernel reports for an open handle (`readlink /proc/self/fd/N`). Step 7 and
/// `final_path` use it. An unlinked file reports `<path> (deleted)`.
pub(super) fn fd_path(fd: BorrowedFd<'_>) -> io::Result<PathBuf> {
    let link = format!("/proc/self/fd/{}", fd.as_raw_fd());
    let bytes = rustix::fs::readlink(link, Vec::new())?.into_bytes();
    Ok(PathBuf::from(OsString::from_vec(bytes)))
}

/// One raw directory entry.
#[derive(Debug)]
pub(super) struct RawEntry<'a> {
    pub name: &'a std::ffi::CStr,
}

/// Enumerates the directory behind `dir` from the start (through a fresh handle) and calls `f`
/// with that handle and each entry until it returns `Break` or the directory ends.
pub(super) fn enumerate(
    dir: BorrowedFd<'_>,
    mut f: impl FnMut(BorrowedFd<'_>, RawEntry<'_>) -> ControlFlow<()>,
) -> io::Result<()> {
    let fresh = reopen_dir(dir)?;
    let mut buf = vec![MaybeUninit::<u8>::uninit(); 64 * 1024];
    let mut iter = RawDir::new(fresh.as_fd(), &mut buf);
    while let Some(entry) = iter.next() {
        let entry = entry?;
        if f(
            fresh.as_fd(),
            RawEntry {
                name: entry.file_name(),
            },
        )
        .is_break()
        {
            break;
        }
    }
    Ok(())
}
