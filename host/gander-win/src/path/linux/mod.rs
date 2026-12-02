// SPDX-License-Identifier: Apache-2.0
//! Linux path resolver and directory listing (`docs/specs/2026-11-01-path-resolution.md`,
//! ADR-0009 #3). Same public API as the Windows resolver.
//!
//! Steps 1-4 (validation, before any syscall: `..`, `.`, empty segments, NUL and the other
//! refused characters) come from [`gander_core::path::ValidatedPath`]; this module performs steps
//! 5-8:
//!
//! - every segment is opened RELATIVE TO THE PARENT HANDLE with `openat2(RESOLVE_BENEATH |
//!   RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS | RESOLVE_NO_XDEV)`, first as `O_PATH |
//!   O_NOFOLLOW` (opens nothing, so a FIFO or device has no side effect), never by a joined path;
//! - a symlink (even one pointing inside the share), a `/proc` magic link and a mount point inside
//!   the share are refused as `reparse_point`, the policy Windows applies to symlinks and
//!   junctions;
//! - only directories and regular files resolve: FIFOs, sockets and devices are `forbidden`;
//! - the final item is reopened readable (`O_RDONLY | O_NOFOLLOW | O_CLOEXEC`) with the same
//!   resolve flags and must be the same inode the `O_PATH` walk found;
//! - the final handle's path (`/proc/self/fd/N`) must be the canonical root or below it (step 7).
//!
//! Linux has no alternate data streams, 8.3 aliases or DOS device names; the validation rules
//! for them still apply (behaviour is identical on every platform). Names are compared the way
//! the filesystem does (case-sensitive, unless a directory has casefolding enabled, which the
//! kernel handles). Hidden files are dot-files.

mod sys;
#[cfg(test)]
mod tests;

#[path = "../common.rs"]
mod common;

use std::fs::File;
use std::io;
use std::ops::ControlFlow;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use gander_core::config::ShareConfig;
use gander_core::path::{
    EntryAttrs, HiddenPatterns, ListFilter, ListedEntry, MAX_LIST_ENTRIES, RejectReason,
    ResolveError, ValidatedPath,
};
use gander_core::protocol::Timestamp;
use gander_core::protocol::files::{EntryKind, ListQuery};
use rustix::fs::{FileType, Statx, StatxFlags, StatxTimestamp};
use rustix::io::Errno;

pub use common::{Enumerated, ListError, Listing};

/// An open share root: an `O_PATH` handle to the root directory, its canonical path and the
/// share's listing options. Cheap to share between threads (`&ShareRoot` is enough to resolve).
#[derive(Debug)]
pub struct ShareRoot {
    fd: OwnedFd,
    /// The kernel's path of the root handle (symlinks resolved), without a trailing `/` unless
    /// the root is `/` itself.
    canonical: PathBuf,
    show_hidden: bool,
    hidden: HiddenPatterns,
}

impl ShareRoot {
    /// Opens `root` (which may itself be a symlink; it is resolved once, here) and records its
    /// canonical form. Fails if the root is not a directory.
    pub fn open(root: &Path, show_hidden: bool, hidden: HiddenPatterns) -> io::Result<Self> {
        let fd = sys::open_root(root)?;
        let st = sys::stat(fd.as_fd())?;
        if sys::file_type(&st) != FileType::Directory {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "share root is not a directory",
            ));
        }
        let canonical = sys::fd_path(fd.as_fd())?;
        Ok(Self {
            fd,
            canonical,
            show_hidden,
            hidden,
        })
    }

    /// Opens the root of a configured share with its `show_hidden` and `hidden_patterns`.
    pub fn from_config(share: &ShareConfig) -> io::Result<Self> {
        let hidden = HiddenPatterns::new(&share.hidden_patterns)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        Self::open(&share.root, share.show_hidden, hidden)
    }

    /// The canonical (symlink-free, absolute) root path recorded at open. Compare it with the
    /// value recorded at share creation to detect a root that moved.
    pub fn canonical_root(&self) -> PathBuf {
        self.canonical.clone()
    }

    /// The share's `show_hidden`.
    pub fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    /// The share's compiled `hidden_patterns`.
    pub fn hidden_patterns(&self) -> &HiddenPatterns {
        &self.hidden
    }

    /// Resolves a protocol path (percent-decoded once by the HTTP layer, raw bytes) to a handle.
    pub fn resolve(&self, protocol_path: &[u8]) -> Result<Resolved, ResolveError> {
        let path = ValidatedPath::parse(protocol_path)?;
        self.resolve_validated(path)
    }

    /// Resolves an already validated path (steps 5-8).
    pub fn resolve_validated(&self, path: ValidatedPath) -> Result<Resolved, ResolveError> {
        // hidden_patterns make entries unresolvable (matched case-insensitively, so a
        // case-sensitive filesystem cannot be used to slip past them).
        if self.hidden.is_hidden(&path.segment_strs()) {
            return Err(RejectReason::NotFound.into());
        }
        let segments = path.segments();
        let mut current: Option<OwnedFd> = None;
        let mut opened: Option<(OwnedFd, bool)> = None;
        for (i, seg) in segments.iter().enumerate() {
            let last = i + 1 == segments.len();
            let parent = current
                .as_ref()
                .map_or_else(|| self.fd.as_fd(), AsFd::as_fd);
            // 6a/6b
            let child = sys::open_path(parent, seg).map_err(errno_to_error)?;
            // 6c/6e
            let st = sys::stat(child.as_fd())?;
            let is_dir = match sys::file_type(&st) {
                FileType::Symlink => return Err(RejectReason::ReparsePoint.into()),
                FileType::Directory => {
                    if sys::is_mount_root(&st) {
                        return Err(RejectReason::ReparsePoint.into());
                    }
                    true
                }
                FileType::RegularFile => false,
                // FIFOs, sockets, devices: never opened for reading.
                _ if last => return Err(RejectReason::Forbidden.into()),
                _ => return Err(RejectReason::NotADirectory.into()),
            };
            if !last && !is_dir {
                return Err(RejectReason::NotADirectory.into());
            }
            if last {
                // Step 8 needs a readable handle: open the same name again, same rules, and make
                // sure it is the same inode (a swap in between is answered `not_found`).
                let fd = sys::open_readable(parent, seg, is_dir).map_err(errno_to_error)?;
                let again = sys::stat(fd.as_fd())?;
                if (again.stx_ino, again.stx_dev_major, again.stx_dev_minor)
                    != (st.stx_ino, st.stx_dev_major, st.stx_dev_minor)
                {
                    return Err(RejectReason::NotFound.into());
                }
                opened = Some((fd, is_dir));
            } else {
                // 6f: the previous parent is dropped (closed) here.
                current = Some(child);
            }
        }
        let (fd, is_dir) = match opened {
            Some(o) => o,
            // The root: a fresh readable handle to the same directory.
            None => (sys::reopen_dir(self.fd.as_fd())?, true),
        };
        // Step 7.
        self.verify_within_root(fd.as_fd())?;
        let name = path.file_name().unwrap_or_default().to_owned();
        Ok(Resolved {
            fd,
            path,
            name,
            kind: if is_dir {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
        })
    }

    /// Step 7: the final handle's path (`/proc/self/fd/N`) must be the canonical root or start
    /// with `canonical_root + '/'`. A mismatch is [`RejectReason::Escaped`]: a check above has a
    /// bug and the caller must log it at error level.
    pub(crate) fn verify_within_root(&self, fd: BorrowedFd<'_>) -> Result<(), ResolveError> {
        let final_path = sys::fd_path(fd)?;
        let got = final_path.as_os_str().as_bytes();
        let root = self.canonical.as_os_str().as_bytes();
        let inside = got == root
            || root == b"/"
            || (got.len() > root.len() && got.starts_with(root) && got[root.len()] == b'/');
        if inside {
            Ok(())
        } else {
            Err(RejectReason::Escaped.into())
        }
    }

    /// Enumerates the directory behind `dir` through its handle, applying the share's listing
    /// filter (always-omitted names, dot-files unless `show_hidden`, `hidden_patterns`). FIFOs,
    /// sockets and devices are not listed. Stops after [`MAX_LIST_ENTRIES`] kept entries and
    /// reports `truncated`.
    pub fn enumerate(&self, dir: &Resolved) -> Result<Enumerated, ListError> {
        if dir.kind != EntryKind::Dir {
            return Err(ListError::NotADirectory);
        }
        let dir_segments = dir.path.segment_strs();
        let filter = ListFilter {
            show_hidden: self.show_hidden,
            hidden: &self.hidden,
            dir: &dir_segments,
        };
        let dir_st = sys::stat(dir.fd.as_fd())?;
        let dir_dev = (dir_st.stx_dev_major, dir_st.stx_dev_minor);
        let mut out = Enumerated::default();
        sys::enumerate(dir.fd.as_fd(), |dirfd, raw| {
            let bytes = raw.name.to_bytes();
            if bytes == b"." || bytes == b".." {
                return ControlFlow::Continue(());
            }
            let Ok(name) = std::str::from_utf8(bytes) else {
                out.unlistable += 1;
                return ControlFlow::Continue(());
            };
            // Gone since the directory was read, or not stat-able: not listed.
            let Ok(st) = sys::stat_at(dirfd, raw.name) else {
                return ControlFlow::Continue(());
            };
            let other_mount =
                (st.stx_dev_major, st.stx_dev_minor) != dir_dev || sys::is_mount_root(&st);
            let (kind, link) = match sys::file_type(&st) {
                FileType::Directory => (EntryKind::Dir, other_mount),
                FileType::RegularFile => (EntryKind::File, other_mount),
                // Shown greyed, never openable; the target is not looked at.
                FileType::Symlink => (EntryKind::File, true),
                _ => return ControlFlow::Continue(()),
            };
            let attrs = attrs_of(name, &st, link);
            if !filter.keeps(name, &attrs) {
                return ControlFlow::Continue(());
            }
            if out.entries.len() == MAX_LIST_ENTRIES {
                out.truncated = true;
                return ControlFlow::Break(());
            }
            out.entries
                .push(entry_of(name.to_owned(), kind, &st, attrs));
            ControlFlow::Continue(())
        })?;
        Ok(out)
    }

    /// One page of the listing of `dir`: [`Self::enumerate`] then
    /// [`gander_core::path::page`] (kinds/ext filters, sort, cursor, limit clamped to
    /// `list_max`).
    pub fn list(
        &self,
        dir: &Resolved,
        query: &ListQuery,
        list_max: u32,
    ) -> Result<Listing, ListError> {
        let all = self.enumerate(dir)?;
        let page = gander_core::path::page(all.entries, query, list_max)?;
        Ok(Listing {
            page,
            truncated: all.truncated,
            unlistable: all.unlistable,
        })
    }
}

/// Linux attributes: dot-files are hidden, an entry without any write bit is read-only, fscrypt
/// marks encrypted; there is no system or cloud-placeholder attribute.
fn attrs_of(name: &str, st: &Statx, link: bool) -> EntryAttrs {
    EntryAttrs {
        hidden: name.starts_with('.'),
        readonly: st.stx_mode & 0o222 == 0,
        system: false,
        cloud_only: false,
        link,
        encrypted: sys::is_encrypted(st),
    }
}

fn entry_of(name: String, kind: EntryKind, st: &Statx, attrs: EntryAttrs) -> ListedEntry {
    ListedEntry {
        name,
        kind,
        size: if kind == EntryKind::Dir || attrs.link {
            0
        } else {
            st.stx_size
        },
        mtime: timestamp(&st.stx_mtime).unwrap_or(Timestamp::UNIX_EPOCH),
        // Creation time where the filesystem records it (ext4, btrfs, xfs, tmpfs).
        ctime: if st.stx_mask & StatxFlags::BTIME.bits() != 0 {
            timestamp(&st.stx_btime)
        } else {
            None
        },
        attrs,
    }
}

fn timestamp(t: &StatxTimestamp) -> Option<Timestamp> {
    let nanos = i128::from(t.tv_sec) * 1_000_000_000 + i128::from(t.tv_nsec);
    Timestamp::from_unix_timestamp_nanos(nanos).ok()
}

/// Step 6b: map an `openat2` failure to a reject reason, or an internal I/O error.
fn errno_to_error(e: Errno) -> ResolveError {
    let reason = match e {
        Errno::NOENT | Errno::NAMETOOLONG => RejectReason::NotFound,
        Errno::ACCESS | Errno::PERM => RejectReason::Forbidden,
        Errno::NOTDIR => RejectReason::NotADirectory,
        // A symlink or magic link on the way, or a mount point (`RESOLVE_NO_XDEV`).
        Errno::LOOP | Errno::XDEV => RejectReason::ReparsePoint,
        other => return ResolveError::Io(other.into()),
    };
    ResolveError::Rejected(reason)
}

/// A resolved share item: an open file descriptor plus what the walk learned about it.
///
/// Directories are open `O_RDONLY | O_DIRECTORY`, files `O_RDONLY`, both `O_CLOEXEC`. All further
/// I/O must go through it (or a duplicate of it).
#[derive(Debug)]
pub struct Resolved {
    fd: OwnedFd,
    path: ValidatedPath,
    name: String,
    kind: EntryKind,
}

impl Resolved {
    /// The validated share-relative path that was requested.
    pub fn path(&self) -> &ValidatedPath {
        &self.path
    }

    /// File or directory.
    pub fn kind(&self) -> EntryKind {
        self.kind
    }

    /// The name of the item as requested, which is the stored name (Linux names are matched
    /// exactly; in a casefolded directory the requested spelling is returned); empty for the
    /// share root.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The open file descriptor.
    pub fn handle(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    /// The item's absolute path as the kernel reports it for the OPEN handle
    /// (`/proc/self/fd/N`). For handing a file to an app (Stream launch): the path comes from
    /// the handle the resolver opened and checked, never from joining the phone's path onto the
    /// root. Fails when the item has been deleted since it was opened.
    pub fn final_path(&self) -> io::Result<PathBuf> {
        let st = sys::stat(self.fd.as_fd())?;
        if st.stx_nlink == 0 {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the item was deleted after it was opened",
            ));
        }
        sys::fd_path(self.fd.as_fd())
    }

    /// Gives up the file descriptor.
    pub fn into_handle(self) -> OwnedFd {
        self.fd
    }

    /// The handle as a `File` for reading (files only; reading a directory fails).
    pub fn into_file(self) -> File {
        File::from(self.fd)
    }

    /// A duplicate of the handle as a `File` (same open file description, shared position).
    pub fn try_clone_file(&self) -> io::Result<File> {
        Ok(File::from(self.fd.try_clone()?))
    }

    /// Stat through the handle (for `GET /stat`). The name is the stored name.
    pub fn stat(&self) -> io::Result<ListedEntry> {
        let st = sys::stat(self.fd.as_fd())?;
        let attrs = attrs_of(&self.name, &st, false);
        Ok(entry_of(self.name.clone(), self.kind, &st, attrs))
    }
}
