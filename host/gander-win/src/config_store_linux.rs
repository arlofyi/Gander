// SPDX-License-Identifier: Apache-2.0
//! Owner-only config file storage on Linux (ADR-0009 #2): the [`SecureFileStore`] behind
//! `gander_core::config`.
//!
//! - The config directory is `$XDG_CONFIG_HOME/gander` (default `$HOME/.config/gander`), data and
//!   cache are `$XDG_DATA_HOME/gander` and `$XDG_CACHE_HOME/gander`.
//! - The directory that holds a config file must be a real directory (not a symlink), owned by the
//!   current user; it is created with mode 0700 and tightened to 0700 if it is looser. A directory
//!   that is a symlink or belongs to someone else is refused (`PermissionDenied`), never used.
//!   Its ancestors may be symlinks (dot-file managers link `~/.config`).
//! - Every write creates a new temporary file next to the target through the directory's handle
//!   (`openat(O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600)`, then `fchmod 0600` so the umask
//!   cannot loosen or tighten it), writes and `fsync`s it, renames it over the target
//!   (`renameat` on the same handle) and `fsync`s the directory. The file is never readable by
//!   anyone else, not even for an instant, and a crash leaves either the old or the new file.
//! - Reads open with `O_NOFOLLOW`: a config file that was replaced by a symlink is refused.
//!
//! There is no DPAPI on Linux. The identity key is protected by these file permissions only, like
//! an SSH key; the host writes it with the plain key scheme (scheme byte 0), so a Windows DPAPI
//! blob (scheme 1) is never mistaken for a key on Linux.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use gander_core::config::SecureFileStore;
use rustix::fs::{AtFlags, FileType, Mode, OFlags, StatxFlags};
use rustix::io::Errno;

/// Mode of the config directory.
const DIR_MODE: u32 = 0o700;
/// Mode of every file written through the store.
const FILE_MODE: u32 = 0o600;

/// The Linux [`SecureFileStore`]: owner-only modes, `O_NOFOLLOW`, atomic replace.
#[derive(Debug, Clone, Copy, Default)]
pub struct LinuxConfigStore;

/// The platform's store under one name on every OS.
pub use LinuxConfigStore as PlatformConfigStore;
/// The name `gander-host` uses for the store (ADR-0009 #1: callers change only their `cfg`
/// gates). Prefer [`PlatformConfigStore`] in new code.
pub use LinuxConfigStore as WindowsConfigStore;

impl SecureFileStore for LinuxConfigStore {
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        let (parent, name) = split(path)?;
        let dir = match open_dir_nofollow(parent) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        check_dir_owner(dir.as_fd())?;
        let fd = match rustix::fs::openat(
            &dir,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NOCTTY,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(Errno::NOENT) => return Ok(None),
            Err(Errno::LOOP) => return Err(refused("the config file is a symlink")),
            Err(e) => return Err(e.into()),
        };
        let st = rustix::fs::fstat(&fd)?;
        if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
            return Err(refused("the config file is not a regular file"));
        }
        let mut out = Vec::new();
        File::from(fd).read_to_end(&mut out)?;
        Ok(Some(out))
    }

    fn write_owner_only(&self, path: &Path, contents: &[u8]) -> io::Result<()> {
        let (parent, name) = split(path)?;
        let dir = match open_dir_nofollow(parent) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                create_owner_only_dir(parent)?;
                open_dir_nofollow(parent)?
            }
            Err(e) => return Err(e),
        };
        secure_dir(dir.as_fd())?;
        let tmp = temp_name(name);
        let result = write_new(dir.as_fd(), &tmp, contents).and_then(|()| {
            rustix::fs::renameat(&dir, &tmp, &dir, name)?;
            rustix::fs::fsync(&dir)?;
            Ok(())
        });
        if result.is_err() {
            let _ = rustix::fs::unlinkat(&dir, &tmp, AtFlags::empty());
        }
        result
    }
}

/// The per-user config directory, `$XDG_CONFIG_HOME/gander` or `$HOME/.config/gander`.
pub fn config_dir() -> io::Result<PathBuf> {
    xdg_dir("XDG_CONFIG_HOME", ".config")
}

/// The per-user data directory (identity key, device registry, logs), `$XDG_DATA_HOME/gander` or
/// `$HOME/.local/share/gander`.
pub fn data_dir() -> io::Result<PathBuf> {
    xdg_dir("XDG_DATA_HOME", ".local/share")
}

/// The per-user cache directory (thumbnails, previews), `$XDG_CACHE_HOME/gander` or
/// `$HOME/.cache/gander`.
pub fn cache_dir() -> io::Result<PathBuf> {
    xdg_dir("XDG_CACHE_HOME", ".cache")
}

/// `$VAR/gander` when `$VAR` is an absolute path (the XDG spec says relative values are
/// invalid and must be ignored), else `$HOME/<fallback>/gander`.
fn xdg_dir(var: &str, fallback: &str) -> io::Result<PathBuf> {
    if let Some(v) = std::env::var_os(var).filter(|v| Path::new(v).is_absolute()) {
        return Ok(PathBuf::from(v).join("gander"));
    }
    std::env::var_os("HOME")
        .filter(|h| Path::new(h).is_absolute())
        .map(|home| PathBuf::from(home).join(fallback).join("gander"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
}

/// The current user's numeric id as a string (the Linux stand-in for the Windows SID string).
pub fn current_user_id_string() -> String {
    rustix::process::geteuid().as_raw().to_string()
}

/// Creates `dir` with mode 0700 (missing ancestors are created with the default mode). An
/// existing `dir` is accepted only if it is a real directory owned by the current user; its mode
/// is then tightened to 0700.
pub fn create_owner_only_dir(dir: &Path) -> io::Result<()> {
    let (parent, name) = split(dir)?;
    std::fs::create_dir_all(parent)?;
    let parent_fd = rustix::fs::open(
        parent,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    match rustix::fs::mkdirat(&parent_fd, name, Mode::from_raw_mode(DIR_MODE)) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(e) => return Err(e.into()),
    }
    let fd = rustix::fs::openat(
        &parent_fd,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(dir_open_error)?;
    secure_dir(fd.as_fd())
}

/// Whether `path` (file or directory) is owner-only: not a symlink, owned by the current user,
/// no permission bits for group or others. Used by tests and the self-check.
pub fn is_owner_only(path: &Path) -> io::Result<bool> {
    let st = rustix::fs::statx(
        rustix::fs::CWD,
        path,
        AtFlags::SYMLINK_NOFOLLOW,
        StatxFlags::TYPE | StatxFlags::MODE | StatxFlags::UID,
    )?;
    let ft = FileType::from_raw_mode(u32::from(st.stx_mode));
    Ok(ft != FileType::Symlink
        && st.stx_uid == rustix::process::geteuid().as_raw()
        && u32::from(st.stx_mode) & 0o077 == 0)
}

fn refused(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, why.to_owned())
}

/// `(parent, file name)` of `path`.
fn split(path: &Path) -> io::Result<(&Path, &OsStr)> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    Ok((parent, name))
}

fn dir_open_error(e: Errno) -> io::Error {
    match e {
        // O_NOFOLLOW on a symlink gives ELOOP; O_DIRECTORY on a file gives ENOTDIR.
        Errno::LOOP => refused("the config directory is a symlink"),
        Errno::NOTDIR => refused("the config directory is not a directory"),
        other => other.into(),
    }
}

/// Opens the directory `dir` itself without following it if it is a symlink (its ancestors are
/// followed).
fn open_dir_nofollow(dir: &Path) -> io::Result<OwnedFd> {
    rustix::fs::open(
        dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(dir_open_error)
}

/// The directory must belong to the current user.
fn check_dir_owner(dir: BorrowedFd<'_>) -> io::Result<rustix::fs::Stat> {
    let st = rustix::fs::fstat(dir)?;
    if st.st_uid != rustix::process::geteuid().as_raw() {
        return Err(refused(
            "the config directory belongs to another user; refusing to use it",
        ));
    }
    Ok(st)
}

/// Owner check plus mode 0700 (tightened if looser).
fn secure_dir(dir: BorrowedFd<'_>) -> io::Result<()> {
    let st = check_dir_owner(dir)?;
    if st.st_mode & 0o7777 != DIR_MODE {
        rustix::fs::fchmod(dir, Mode::from_raw_mode(DIR_MODE))?;
    }
    Ok(())
}

fn temp_name(name: &OsStr) -> std::ffi::OsString {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp = std::ffi::OsString::from(".");
    tmp.push(name);
    tmp.push(format!(".tmp-{}-{n}", std::process::id()));
    tmp
}

fn write_new(dir: BorrowedFd<'_>, name: &OsStr, contents: &[u8]) -> io::Result<()> {
    let fd = rustix::fs::openat(
        dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(FILE_MODE),
    )?;
    rustix::fs::fchmod(&fd, Mode::from_raw_mode(FILE_MODE))?;
    let mut file = File::from(fd);
    file.write_all(contents)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gander_core::config::{
        AppCatalogue, ConfigFile, DevicesFile, HostConfig, ShareConfig, ShareGrant,
    };
    use gander_core::protocol::files::{Permission, StreamDecision};
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// A unique scratch directory under the system temp dir, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "gander-linux-cfg-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sample_config(root: &Path) -> HostConfig {
        let mut cfg = HostConfig::default();
        cfg.shares.push(ShareConfig {
            id: "shr_test".into(),
            name: "Test".into(),
            root: root.to_path_buf(),
            show_hidden: false,
            show_path: false,
            hidden_patterns: vec![],
            index_skip: None,
            stream_default: StreamDecision::Ask,
            grants: vec![ShareGrant {
                device: "dev_test".into(),
                permissions: vec![Permission::List, Permission::Fetch],
            }],
        });
        cfg
    }

    fn mode(p: &Path) -> u32 {
        std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn save_creates_owner_only_dir_and_files() {
        let scratch = Scratch::new("acl");
        let dir = scratch.0.join("gander");
        let store = LinuxConfigStore;
        let cfg = sample_config(&scratch.0);

        cfg.save(&store, &dir).unwrap();
        DevicesFile::default().save(&store, &dir).unwrap();
        AppCatalogue::default().save(&store, &dir).unwrap();

        assert!(is_owner_only(&dir).unwrap(), "config dir is not owner-only");
        assert_eq!(mode(&dir), 0o700);
        for name in ["config.toml", "devices.toml", "apps.toml"] {
            assert!(is_owner_only(&dir.join(name)).unwrap(), "{name}");
            assert_eq!(mode(&dir.join(name)), 0o600, "{name}");
        }
        assert_eq!(HostConfig::load(&store, &dir).unwrap(), cfg);

        // No temporary files are left behind.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn overwrite_keeps_owner_only_and_replaces_contents() {
        let scratch = Scratch::new("replace");
        let dir = scratch.0.join("gander");
        let store = LinuxConfigStore;
        let mut cfg = sample_config(&scratch.0);
        cfg.save(&store, &dir).unwrap();
        cfg.shares[0].name = "Renamed".into();
        cfg.save(&store, &dir).unwrap();
        assert!(is_owner_only(&HostConfig::path_in(&dir)).unwrap());
        assert_eq!(
            HostConfig::load(&store, &dir).unwrap().shares[0].name,
            "Renamed"
        );
    }

    #[test]
    fn loose_existing_dir_is_tightened_and_plain_file_is_not_owner_only() {
        let scratch = Scratch::new("loose");
        let dir = scratch.0.join("gander");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let plain = dir.join("plain.txt");
        std::fs::write(&plain, b"x").unwrap();
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!is_owner_only(&plain).unwrap());
        assert!(!is_owner_only(&dir).unwrap());
        LinuxConfigStore
            .write_owner_only(&dir.join("k"), b"secret")
            .unwrap();
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("k")), 0o600);
    }

    #[test]
    fn symlinked_dir_or_file_is_refused() {
        let scratch = Scratch::new("symlink");
        let real = scratch.0.join("real");
        std::fs::create_dir_all(&real).unwrap();
        let link = scratch.0.join("gander");
        symlink(&real, &link).unwrap();
        let err = LinuxConfigStore
            .write_owner_only(&link.join("config.toml"), b"x")
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(!real.join("config.toml").exists());
        assert!(LinuxConfigStore.read(&link.join("config.toml")).is_err());
        assert!(create_owner_only_dir(&link).is_err());

        // A file replaced by a symlink is not read through.
        let dir = scratch.0.join("ok");
        LinuxConfigStore
            .write_owner_only(&dir.join("a.toml"), b"a")
            .unwrap();
        std::fs::write(scratch.0.join("elsewhere"), b"other").unwrap();
        symlink(scratch.0.join("elsewhere"), dir.join("b.toml")).unwrap();
        assert_eq!(
            LinuxConfigStore
                .read(&dir.join("b.toml"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        // Writing over the symlink replaces the link, never the file it points at.
        LinuxConfigStore
            .write_owner_only(&dir.join("b.toml"), b"new")
            .unwrap();
        assert_eq!(
            std::fs::read(scratch.0.join("elsewhere")).unwrap(),
            b"other"
        );
        assert_eq!(
            LinuxConfigStore.read(&dir.join("b.toml")).unwrap().unwrap(),
            b"new"
        );
    }

    #[test]
    fn missing_file_reads_as_none() {
        let scratch = Scratch::new("missing");
        assert!(
            LinuxConfigStore
                .read(&scratch.0.join("nope.toml"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn invalid_config_is_not_written() {
        let scratch = Scratch::new("invalid");
        let dir = scratch.0.join("gander");
        let mut cfg = HostConfig::default();
        cfg.listener.port = 0;
        assert!(cfg.save(&LinuxConfigStore, &dir).is_err());
        assert!(!HostConfig::path_in(&dir).exists());
    }

    #[test]
    fn xdg_dirs_end_in_gander() {
        for d in [config_dir(), data_dir(), cache_dir()] {
            let d = d.unwrap();
            assert!(d.is_absolute() && d.ends_with("gander"), "{}", d.display());
        }
        assert!(current_user_id_string().parse::<u32>().is_ok());
    }
}
