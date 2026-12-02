// SPDX-License-Identifier: Apache-2.0
//! Directory change notifications on Linux (inotify) for the events channel. Same public API as
//! the Windows `ReadDirectoryChangesW` watcher.
//!
//! One [`Watcher`] owns one inotify instance and one thread. [`Watcher::watch`] takes a handle to
//! an ALREADY RESOLVED directory (the host gets it from `path::ShareRoot::resolve`, so the
//! symlink and mount rules of the path resolver apply) and adds an inotify watch for exactly that
//! directory through `/proc/self/fd/N` (the kernel follows the magic link to the open inode; no
//! name from the phone is looked up again). Watches are not recursive. The callback receives a
//! [`Batch`] per read of the inotify queue; it runs on the watcher thread and must return quickly
//! (set a flag, send on a channel).
//!
//! # Several watches on one directory
//!
//! inotify keeps one watch descriptor per inode and instance, so two guards on the same directory
//! share it. The registry maps each descriptor to its guards; the descriptor is removed when the
//! last of them is dropped. Adding and removing happen under one lock, so they never interleave.
//!
//! # Overflow and deletion
//!
//! When the kernel queue overflows (`IN_Q_OVERFLOW`, events were lost) every watch gets a batch
//! with `overflow: true` and no changes (treat the whole directory as changed), the counterpart
//! of a Windows buffer overflow. When a watched directory is deleted or its filesystem unmounted
//! (`IN_IGNORED` after `IN_DELETE_SELF`/`IN_UNMOUNT`), its watches get one final batch with
//! `ended: true` and are unregistered.
//!
//! # Lifetime
//!
//! No kernel-owned memory is involved (unlike overlapped I/O), so dropping a [`WatchGuard`]
//! unregisters it at once. A callback already running is waited for (except when the guard is
//! dropped from inside a callback), so no callback starts or runs after the guard's drop returned.

use std::collections::HashMap;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use rustix::event::{EventfdFlags, PollFd, PollFlags};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use rustix::io::Errno;

/// Bytes read from the inotify queue at a time (each record is 16 bytes plus the name).
const BUFFER_BYTES: usize = 64 * 1024;

/// What a listing shows: names, kinds, sizes, modification times and attributes.
const MASK: WatchFlags = WatchFlags::CREATE
    .union(WatchFlags::DELETE)
    .union(WatchFlags::MODIFY)
    .union(WatchFlags::ATTRIB)
    .union(WatchFlags::MOVED_FROM)
    .union(WatchFlags::MOVED_TO)
    .union(WatchFlags::DELETE_SELF)
    .union(WatchFlags::ONLYDIR)
    .union(WatchFlags::EXCL_UNLINK);

/// What happened to an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Created.
    Added,
    /// Deleted.
    Removed,
    /// Content, size, timestamps or attributes changed.
    Modified,
    /// The old name of a renamed entry.
    RenamedFrom,
    /// The new name of a renamed entry.
    RenamedTo,
    /// An event this code does not map (the raw inotify mask).
    Other(u32),
}

impl Action {
    fn from_flags(flags: ReadFlags) -> Self {
        let f = flags - ReadFlags::ISDIR;
        if f.contains(ReadFlags::CREATE) {
            Action::Added
        } else if f.contains(ReadFlags::DELETE) {
            Action::Removed
        } else if f.intersects(ReadFlags::MODIFY | ReadFlags::ATTRIB) {
            Action::Modified
        } else if f.contains(ReadFlags::MOVED_FROM) {
            Action::RenamedFrom
        } else if f.contains(ReadFlags::MOVED_TO) {
            Action::RenamedTo
        } else {
            Action::Other(f.bits())
        }
    }
}

/// One changed entry of the watched directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// What happened.
    pub action: Action,
    /// The entry's name inside the watched directory (lossy UTF-8).
    pub name: String,
}

/// What one read of the notification queue reports for one watch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    /// The changes, in the order the OS reported them.
    pub changes: Vec<Change>,
    /// The OS queue overflowed: changes were lost, treat the whole directory as changed.
    pub overflow: bool,
    /// The watch stopped for good (directory deleted, filesystem unmounted); no more batches
    /// follow.
    pub ended: bool,
}

type Callback = Box<dyn Fn(&Batch) + Send + Sync + 'static>;

struct WatchState {
    wd: i32,
    callback: Callback,
    /// The guard was dropped: no callback may start from now on.
    dropped: Mutex<bool>,
    /// Held while the callback runs, so dropping the guard can wait for a call in flight.
    calling: Mutex<()>,
}

#[derive(Default)]
struct Registry {
    watches: HashMap<usize, Arc<WatchState>>,
    by_wd: HashMap<i32, Vec<usize>>,
    shutdown: bool,
}

struct Shared {
    inotify: OwnedFd,
    wake: OwnedFd,
    registry: Mutex<Registry>,
    next_key: AtomicUsize,
}

impl Shared {
    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Unregisters `key`; removes the inotify watch when it was the last guard on its directory.
    fn remove(&self, key: usize) {
        let mut reg = self.registry();
        let Some(state) = reg.watches.remove(&key) else {
            return;
        };
        let now_empty = match reg.by_wd.get_mut(&state.wd) {
            Some(keys) => {
                keys.retain(|k| *k != key);
                keys.is_empty()
            }
            None => false,
        };
        if now_empty {
            reg.by_wd.remove(&state.wd);
            // EINVAL: the kernel already dropped it (directory deleted); nothing to do.
            let _ = inotify::remove_watch(&self.inotify, state.wd);
        }
    }

    fn wake(&self) {
        let _ = rustix::io::write(&self.wake, &1u64.to_ne_bytes());
    }
}

fn call(callback: &Callback, batch: &Batch) {
    // A panic in a user callback must not kill the thread that serves every watch.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(batch)));
}

/// Runs the callback unless the guard has been dropped (see `WatchGuard::drop`).
fn deliver(state: &WatchState, batch: &Batch) {
    let _calling = state.calling.lock().unwrap_or_else(|e| e.into_inner());
    if *state.dropped.lock().unwrap_or_else(|e| e.into_inner()) {
        return;
    }
    call(&state.callback, batch);
}

/// What one drain of the queue found.
#[derive(Default)]
struct Drained {
    /// Changes per watch descriptor, in order.
    changes: HashMap<i32, Vec<Change>>,
    /// Descriptors whose order of first appearance is kept for delivery.
    order: Vec<i32>,
    overflow: bool,
    /// Descriptors the kernel removed (`IN_IGNORED`).
    ended: Vec<i32>,
}

/// Reads everything queued (the instance is non-blocking).
fn drain(fd: BorrowedFd<'_>, buf: &mut [MaybeUninit<u8>]) -> io::Result<Drained> {
    let mut out = Drained::default();
    let mut reader = inotify::Reader::new(fd, buf);
    loop {
        let event = match reader.next() {
            Ok(e) => e,
            Err(Errno::AGAIN) => break,
            Err(Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
        };
        let flags = event.events();
        if flags.contains(ReadFlags::QUEUE_OVERFLOW) {
            out.overflow = true;
            continue;
        }
        let wd = event.wd();
        if flags.contains(ReadFlags::IGNORED) {
            out.ended.push(wd);
            continue;
        }
        // DELETE_SELF is followed by IGNORED, which ends the watch.
        let Some(name) = event.file_name() else {
            continue;
        };
        let change = Change {
            action: Action::from_flags(flags),
            name: String::from_utf8_lossy(name.to_bytes()).into_owned(),
        };
        out.changes
            .entry(wd)
            .or_insert_with(|| {
                out.order.push(wd);
                Vec::new()
            })
            .push(change);
    }
    Ok(out)
}

fn dispatch(shared: &Shared, d: Drained) {
    if d.overflow {
        let all: Vec<_> = shared.registry().watches.values().cloned().collect();
        let batch = Batch {
            overflow: true,
            ..Batch::default()
        };
        for state in all {
            deliver(&state, &batch);
        }
    }
    let mut changes = d.changes;
    for wd in d.order {
        let Some(list) = changes.remove(&wd) else {
            continue;
        };
        let states = states_of(shared, wd);
        let batch = Batch {
            changes: list,
            ..Batch::default()
        };
        for state in states {
            deliver(&state, &batch);
        }
    }
    for wd in d.ended {
        // Unregister first (the kernel watch is gone), then tell each guard.
        let states: Vec<Arc<WatchState>> = {
            let mut reg = shared.registry();
            let keys = reg.by_wd.remove(&wd).unwrap_or_default();
            keys.iter().filter_map(|k| reg.watches.remove(k)).collect()
        };
        let batch = Batch {
            ended: true,
            ..Batch::default()
        };
        for state in states {
            deliver(&state, &batch);
        }
    }
}

fn states_of(shared: &Shared, wd: i32) -> Vec<Arc<WatchState>> {
    let reg = shared.registry();
    reg.by_wd
        .get(&wd)
        .into_iter()
        .flatten()
        .filter_map(|k| reg.watches.get(k).cloned())
        .collect()
}

fn run(shared: Arc<Shared>) {
    let mut buf = vec![MaybeUninit::<u8>::uninit(); BUFFER_BYTES];
    loop {
        let mut fds = [
            PollFd::new(&shared.inotify, PollFlags::IN),
            PollFd::new(&shared.wake, PollFlags::IN),
        ];
        match rustix::event::poll(&mut fds, None) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(_) => break, // poll itself failed: give up
        }
        let (ino_ready, wake_ready) = (!fds[0].revents().is_empty(), !fds[1].revents().is_empty());
        if wake_ready {
            let mut b = [0u8; 8];
            let _ = rustix::io::read(&shared.wake, &mut b);
            if shared.registry().shutdown {
                break;
            }
        }
        if ino_ready {
            match drain(shared.inotify.as_fd(), &mut buf) {
                Ok(d) => dispatch(&shared, d),
                Err(_) => break,
            }
        }
    }
}

struct WatcherInner {
    shared: Arc<Shared>,
    /// The watcher thread, on which every callback runs.
    thread_id: std::thread::ThreadId,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for WatcherInner {
    fn drop(&mut self) {
        self.shared.registry().shutdown = true;
        self.shared.wake();
        let thread = self
            .thread
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(t) = thread
            // Joining oneself (a callback that held the last reference) would deadlock.
            && t.thread().id() != std::thread::current().id()
        {
            let _ = t.join();
        }
    }
}

/// Owns the inotify instance and the thread that serves every [`WatchGuard`] created from it.
/// Cheap to clone; the thread stops when the last clone and the last guard are gone.
#[derive(Clone)]
pub struct Watcher {
    inner: Arc<WatcherInner>,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher")
            .field("watches", &self.watch_count())
            .finish_non_exhaustive()
    }
}

impl Watcher {
    /// Creates the inotify instance and starts the thread.
    pub fn new() -> io::Result<Self> {
        let ino = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        let wake = rustix::event::eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let shared = Arc::new(Shared {
            inotify: ino,
            wake,
            registry: Mutex::new(Registry::default()),
            next_key: AtomicUsize::new(1),
        });
        let thread = std::thread::Builder::new()
            .name("gander-dir-watch".to_owned())
            .spawn({
                let shared = Arc::clone(&shared);
                move || run(shared)
            })?;
        Ok(Self {
            inner: Arc::new(WatcherInner {
                shared,
                thread_id: thread.thread().id(),
                thread: Mutex::new(Some(thread)),
            }),
        })
    }

    /// Watches the directory behind `dir` (an open directory handle, for example a resolved share
    /// directory). `on_batch` runs on the watcher thread for every read of the queue that has
    /// news for this directory; dropping the returned guard stops the watch.
    pub fn watch(
        &self,
        dir: BorrowedFd<'_>,
        on_batch: impl Fn(&Batch) + Send + Sync + 'static,
    ) -> io::Result<WatchGuard> {
        let shared = &self.inner.shared;
        let proc_path = format!("/proc/self/fd/{}", dir.as_raw_fd());
        let key = shared.next_key.fetch_add(1, Ordering::Relaxed);
        let mut reg = shared.registry();
        // Under the registry lock: a concurrent drop cannot remove this descriptor in between.
        let wd = inotify::add_watch(&shared.inotify, proc_path, MASK)?;
        let state = Arc::new(WatchState {
            wd,
            callback: Box::new(on_batch),
            dropped: Mutex::new(false),
            calling: Mutex::new(()),
        });
        reg.watches.insert(key, Arc::clone(&state));
        reg.by_wd.entry(wd).or_default().push(key);
        drop(reg);
        Ok(WatchGuard {
            state,
            key,
            watcher: Arc::clone(&self.inner),
        })
    }

    /// Number of watches currently registered (guards alive and not ended).
    pub fn watch_count(&self) -> usize {
        self.inner.shared.registry().watches.len()
    }
}

/// A running watch; dropping it stops the watch.
pub struct WatchGuard {
    state: Arc<WatchState>,
    key: usize,
    watcher: Arc<WatcherInner>,
}

impl std::fmt::Debug for WatchGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchGuard")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        *self.state.dropped.lock().unwrap_or_else(|e| e.into_inner()) = true;
        // Already gone when the watch ended; harmless then.
        self.watcher.shared.remove(self.key);
        // A callback may have passed its `dropped` check just before this drop: wait for it to
        // return, so none runs after the guard is gone. A guard dropped from inside its own
        // callback runs on the watcher thread, which already holds the lock: skip the wait.
        if std::thread::current().id() != self.watcher.thread_id {
            drop(self.state.calling.lock().unwrap_or_else(|e| e.into_inner()));
        }
    }
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
