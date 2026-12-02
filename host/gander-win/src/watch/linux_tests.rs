// SPDX-License-Identifier: Apache-2.0
//! Tests for the Linux watcher: the same behaviour the Windows tests check, on a temp dir, plus
//! shared descriptors and a real queue overflow.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p = std::env::temp_dir().join(format!(
            "gander-linux-watch-{}-{}-{nanos:x}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A directory handle like the resolver's: read-only, directory.
fn open_dir(path: &Path) -> fs::File {
    fs::File::open(path).expect("open directory handle")
}

fn collect(watcher: &Watcher, dir: &Path) -> (WatchGuard, Receiver<Batch>) {
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let file = open_dir(dir);
    let guard = watcher
        .watch(file.as_fd(), move |b| {
            let _ = tx.lock().unwrap().send(b.clone());
        })
        .expect("watch");
    (guard, rx)
}

fn wait_for(rx: &Receiver<Batch>, what: impl Fn(&Change) -> bool) -> Batch {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(b) if b.changes.iter().any(&what) => return b,
            Ok(_) => {}
            Err(_) => panic!("expected change not reported within 2 s"),
        }
    }
}

fn wait_count(watcher: &Watcher, n: usize) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while watcher.watch_count() != n {
        assert!(
            Instant::now() < deadline,
            "watches left: {}",
            watcher.watch_count()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn action_mapping() {
    assert_eq!(
        Action::from_flags(ReadFlags::CREATE | ReadFlags::ISDIR),
        Action::Added
    );
    assert_eq!(Action::from_flags(ReadFlags::DELETE), Action::Removed);
    assert_eq!(Action::from_flags(ReadFlags::ATTRIB), Action::Modified);
    assert_eq!(
        Action::from_flags(ReadFlags::MOVED_FROM),
        Action::RenamedFrom
    );
    assert_eq!(Action::from_flags(ReadFlags::MOVED_TO), Action::RenamedTo);
    assert!(matches!(
        Action::from_flags(ReadFlags::OPEN),
        Action::Other(_)
    ));
}

#[test]
fn reports_create_modify_rename_and_delete() {
    let tmp = TempDir::new();
    let watcher = Watcher::new().unwrap();
    let (_guard, rx) = collect(&watcher, &tmp.0);
    let file = tmp.0.join("a.txt");

    fs::write(&file, b"one").unwrap();
    wait_for(&rx, |c| c.action == Action::Added && c.name == "a.txt");

    fs::write(&file, b"two, longer").unwrap();
    wait_for(&rx, |c| c.action == Action::Modified && c.name == "a.txt");

    fs::rename(&file, tmp.0.join("b.txt")).unwrap();
    let b = wait_for(&rx, |c| c.action == Action::RenamedTo && c.name == "b.txt");
    assert!(
        b.changes
            .iter()
            .any(|c| c.action == Action::RenamedFrom && c.name == "a.txt"),
        "rename pair arrives in one read: {b:?}"
    );

    fs::remove_file(tmp.0.join("b.txt")).unwrap();
    wait_for(&rx, |c| c.action == Action::Removed && c.name == "b.txt");

    fs::create_dir(tmp.0.join("sub")).unwrap();
    wait_for(&rx, |c| c.action == Action::Added && c.name == "sub");
}

#[test]
fn is_not_recursive_and_directories_are_independent() {
    let tmp = TempDir::new();
    fs::create_dir(tmp.0.join("one")).unwrap();
    fs::create_dir(tmp.0.join("two")).unwrap();
    let watcher = Watcher::new().unwrap();
    let (_g1, rx1) = collect(&watcher, &tmp.0.join("one"));
    let (_g2, rx2) = collect(&watcher, &tmp.0.join("two"));
    assert_eq!(watcher.watch_count(), 2);

    fs::create_dir(tmp.0.join("one").join("deep")).unwrap();
    wait_for(&rx1, |c| c.name == "deep");
    fs::write(tmp.0.join("one").join("deep").join("f.txt"), b"x").unwrap();
    fs::write(tmp.0.join("two").join("t.txt"), b"x").unwrap();
    wait_for(&rx2, |c| c.name == "t.txt");
    std::thread::sleep(Duration::from_millis(200));
    while let Ok(b) = rx1.try_recv() {
        assert!(
            !b.changes.iter().any(|c| c.name.contains("f.txt")),
            "subtree change leaked into a non-recursive watch: {b:?}"
        );
    }
    assert!(
        rx2.try_iter()
            .all(|b| b.changes.iter().all(|c| c.name != "deep")),
        "directories must not see each other's changes"
    );
}

#[test]
fn two_guards_on_one_directory_share_the_descriptor() {
    let tmp = TempDir::new();
    let watcher = Watcher::new().unwrap();
    let (g1, rx1) = collect(&watcher, &tmp.0);
    let (_g2, rx2) = collect(&watcher, &tmp.0);
    assert_eq!(watcher.watch_count(), 2);
    fs::write(tmp.0.join("a.txt"), b"x").unwrap();
    wait_for(&rx1, |c| c.name == "a.txt");
    wait_for(&rx2, |c| c.name == "a.txt");
    // Dropping one guard must not remove the shared kernel watch.
    drop(g1);
    assert_eq!(watcher.watch_count(), 1);
    fs::write(tmp.0.join("b.txt"), b"x").unwrap();
    wait_for(&rx2, |c| c.name == "b.txt");
    assert!(
        rx1.try_iter()
            .all(|b| b.changes.iter().all(|c| c.name != "b.txt"))
    );
}

#[test]
fn no_callbacks_after_the_guard_is_dropped() {
    let tmp = TempDir::new();
    let watcher = Watcher::new().unwrap();
    let (guard, rx) = collect(&watcher, &tmp.0);
    fs::write(tmp.0.join("a.txt"), b"x").unwrap();
    wait_for(&rx, |c| c.name == "a.txt");
    drop(guard);
    wait_count(&watcher, 0);
    while rx.try_recv().is_ok() {}
    fs::write(tmp.0.join("late.txt"), b"x").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        rx.try_recv().is_err(),
        "callback after the guard was dropped"
    );
}

#[test]
fn churn_of_create_and_cancel_is_safe() {
    let tmp = TempDir::new();
    let watcher = Watcher::new().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    for i in 0..60 {
        let file = open_dir(&tmp.0);
        let hits = Arc::clone(&hits);
        let guard = watcher
            .watch(file.as_fd(), move |_| {
                hits.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap();
        if i % 3 == 0 {
            let _ = fs::write(tmp.0.join(format!("f{i}.txt")), b"x");
        }
        drop(guard);
    }
    wait_count(&watcher, 0);
}

#[test]
fn guards_keep_the_watcher_alive_and_dropping_everything_joins_the_thread() {
    let tmp = TempDir::new();
    let (guard, rx) = {
        let watcher = Watcher::new().unwrap();
        collect(&watcher, &tmp.0)
    };
    fs::write(tmp.0.join("a.txt"), b"x").unwrap();
    wait_for(&rx, |c| c.name == "a.txt");
    let t0 = Instant::now();
    drop(guard); // last reference: wakes and joins the thread
    assert!(t0.elapsed() < Duration::from_secs(2));
}

#[test]
fn deleting_the_watched_directory_ends_the_watch() {
    let tmp = TempDir::new();
    let dir = tmp.0.join("victim");
    fs::create_dir(&dir).unwrap();
    let watcher = Watcher::new().unwrap();
    let (guard, rx) = collect(&watcher, &dir);
    fs::write(dir.join("f.txt"), b"x").unwrap();
    wait_for(&rx, |c| c.name == "f.txt");
    fs::remove_file(dir.join("f.txt")).unwrap();
    fs::remove_dir(&dir).unwrap();
    // inotify always reports the deletion: one final `ended` batch, then nothing registered.
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut ended = false;
    while !ended {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(b) => ended = b.ended,
            Err(_) => panic!("no ended batch after the directory was deleted"),
        }
    }
    wait_count(&watcher, 0);
    drop(guard);
    assert_eq!(watcher.watch_count(), 0);
}

#[test]
fn a_panicking_callback_does_not_stop_other_watches() {
    let tmp = TempDir::new();
    fs::create_dir(tmp.0.join("bad")).unwrap();
    fs::create_dir(tmp.0.join("good")).unwrap();
    let watcher = Watcher::new().unwrap();
    let bad = open_dir(&tmp.0.join("bad"));
    let _bad_guard = watcher
        .watch(bad.as_fd(), |_| panic!("callback bug"))
        .unwrap();
    let (_good_guard, rx) = collect(&watcher, &tmp.0.join("good"));
    fs::write(tmp.0.join("bad").join("x.txt"), b"x").unwrap();
    fs::write(tmp.0.join("good").join("y.txt"), b"x").unwrap();
    wait_for(&rx, |c| c.name == "y.txt");
    fs::write(tmp.0.join("good").join("z.txt"), b"x").unwrap();
    wait_for(&rx, |c| c.name == "z.txt");
}

#[test]
fn a_guard_dropped_inside_its_callback_does_not_deadlock() {
    let tmp = TempDir::new();
    let watcher = Watcher::new().unwrap();
    let slot: Arc<Mutex<Option<WatchGuard>>> = Arc::new(Mutex::new(None));
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let file = open_dir(&tmp.0);
    let guard = watcher
        .watch(file.as_fd(), {
            let slot = Arc::clone(&slot);
            move |_| {
                let g = slot.lock().unwrap().take();
                drop(g);
                let _ = tx.lock().unwrap().send(());
            }
        })
        .unwrap();
    *slot.lock().unwrap() = Some(guard);
    fs::write(tmp.0.join("a.txt"), b"x").unwrap();
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    wait_count(&watcher, 0);
}

#[test]
fn queue_overflow_is_reported_to_every_watch() {
    let max: usize = fs::read_to_string("/proc/sys/fs/inotify/max_queued_events")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(usize::MAX);
    if max > 100_000 {
        println!("SKIPPED  queue_overflow: max_queued_events is {max}, too many files to create");
        return;
    }
    let tmp = TempDir::new();
    fs::create_dir(tmp.0.join("busy")).unwrap();
    fs::create_dir(tmp.0.join("quiet")).unwrap();
    let watcher = Watcher::new().unwrap();
    // The busy watch's first callback blocks the watcher thread until the queue has overflowed.
    let (release_tx, release_rx) = channel::<()>();
    let release_rx = Mutex::new(release_rx);
    let (busy_tx, busy_rx) = channel::<Batch>();
    let busy_tx = Mutex::new(busy_tx);
    let blocked = AtomicUsize::new(0);
    let busy_dir = open_dir(&tmp.0.join("busy"));
    let _busy = watcher
        .watch(busy_dir.as_fd(), move |b| {
            if blocked.fetch_add(1, Ordering::SeqCst) == 0 {
                let _ = release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(30));
            }
            let _ = busy_tx.lock().unwrap().send(b.clone());
        })
        .unwrap();
    let (_quiet, quiet_rx) = collect(&watcher, &tmp.0.join("quiet"));
    fs::write(tmp.0.join("busy").join("first"), b"x").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    // One IN_CREATE per new empty file; one more than the queue holds overflows it.
    for i in 0..(max + 64) {
        fs::write(tmp.0.join("busy").join(format!("f{i}")), b"").unwrap();
    }
    release_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut busy_overflow = false;
    while !busy_overflow {
        let left = deadline.saturating_duration_since(Instant::now());
        busy_overflow = busy_rx.recv_timeout(left).expect("busy batch").overflow;
    }
    let left = deadline.saturating_duration_since(Instant::now());
    let mut quiet_overflow = false;
    while !quiet_overflow {
        quiet_overflow = quiet_rx.recv_timeout(left).expect("quiet batch").overflow;
    }
}
