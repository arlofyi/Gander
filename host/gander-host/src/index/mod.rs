// SPDX-License-Identifier: Apache-2.0
//! The host's own search index (S1, `docs/specs/2026-12-10-self-update-and-search.md` Part 2): a
//! per-share index of names, kept on disk in `<data_dir>/index/<share>.redb` ([`store`]) by one
//! background thread per share.
//!
//! # What is indexed
//!
//! The crawler walks the share through the path resolver exactly like a listing: every folder is
//! opened with [`ShareRoot::resolve`] from the share root and read with [`ShareRoot::enumerate`],
//! so hidden and system entries follow the share's `show_hidden`, the always-omitted names and the
//! `hidden_patterns` are left out, symlinks and junctions are never followed (a linked folder is a
//! name, never descended), and nothing outside the root is reached. Folders on the share's skip
//! list (`index_skip`, default [`gander_core::config::DEFAULT_INDEX_SKIP`]) are indexed as names
//! but not descended. At most [`IndexConfig::max_entries`] entries (2,000,000) are kept; then the
//! index is `truncated`.
//!
//! # Keeping it current
//!
//! - A full crawl when the file is new, incomplete, of another schema or built under other share
//!   options (the binding: root, `show_hidden`, `hidden_patterns`, skip list).
//! - Every [`IndexConfig::refresh`] (30 min) and at start, a refresh pass `stat`s every indexed
//!   folder and re-reads only those whose mtime changed (adding, removing or renaming a child
//!   changes a folder's mtime). New sub-folders are crawled, vanished ones removed with
//!   everything below them.
//! - Folders the events watcher reports as changed (folders a phone has open) are re-read at once
//!   ([`IndexService::dir_changed`]).
//! - The crawler waits while a Stream session runs ([`IndexService::set_busy`]) and runs at the
//!   lowest priority the OS gives a thread without privileges (`nice` 19 and the idle I/O class on
//!   Linux, background mode on Windows).
//!
//! # Trust
//!
//! The index is a cache, never an authority: [`ShareIndex::search`] only ranks candidate paths.
//! The API resolves every candidate again through the path resolver and the listing filter and
//! takes the entry from the handle (`api/indexed.rs`, `Mapper`), so a stale row cannot name
//! anything a listing would not show.

pub mod localsearch;
pub mod store;

use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gander_core::config::{HostConfig, ShareConfig};
use gander_core::filetypes::TypeGroup;
use gander_core::protocol::ShareId;
use gander_core::protocol::files::EntryKind;
use gander_core::search::{NameQuery, SearchFilters, SearchSort, SortKeys, compare_hits, fold};
use gander_win::path::ShareRoot;
use redb::ReadableDatabase;

use store::{Batch, Row, Store, db_err};

/// Limits and timing of the index.
#[derive(Debug, Clone)]
pub struct IndexConfig {
    /// Entries per share at most (2,000,000); then the crawl stops and the index is `truncated`.
    pub max_entries: u64,
    /// Time between refresh passes (30 min).
    pub refresh: Duration,
    /// Rows per write transaction while crawling.
    pub batch: usize,
    /// How often a paused crawler looks again (2 s).
    pub busy_poll: Duration,
    /// How long before a share whose folder could not be opened is tried again (60 s).
    pub retry: Duration,
    /// Run the crawler at the lowest priority (default; `false` only for measurements).
    pub low_priority: bool,
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            max_entries: 2_000_000,
            refresh: Duration::from_secs(30 * 60),
            batch: 5_000,
            busy_poll: Duration::from_secs(2),
            retry: Duration::from_secs(60),
            low_priority: true,
        }
    }
}

/// What a share's index can do now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexState {
    /// Not usable (the folder cannot be opened, the file cannot be written, or not started).
    Off {
        /// Why, for the Shares page.
        reason: String,
    },
    /// The first crawl is running; searches walk meanwhile.
    Building {
        /// Entries so far.
        count: u64,
    },
    /// Searches are answered from the index.
    Ready {
        /// Entries.
        count: u64,
        /// The entry cap stopped the crawl.
        truncated: bool,
    },
}

impl IndexState {
    /// Whether searches can use it.
    pub fn is_ready(&self) -> bool {
        matches!(self, IndexState::Ready { .. })
    }
}

/// Whether the host is busy (a Stream session runs): the crawler waits.
pub type BusyFn = Arc<dyn Fn() -> bool + Send + Sync>;

/// The share options an index was built under; another value means a rebuild.
#[derive(Debug, Clone, PartialEq, Eq)]
struct IndexKey {
    root: PathBuf,
    show_hidden: bool,
    hidden_patterns: Vec<String>,
    skip: Vec<String>,
}

impl IndexKey {
    fn of(share: &ShareConfig) -> Self {
        Self {
            root: share.root.clone(),
            show_hidden: share.show_hidden,
            hidden_patterns: share.hidden_patterns.clone(),
            skip: share.index_skip(),
        }
    }

    /// The `binding` stored in the file.
    fn binding(&self) -> String {
        let mut h = blake3::Hasher::new();
        h.update(b"gander-name-index-v1\0");
        let root = self.root.to_string_lossy();
        let mut part = |s: &str| {
            h.update(&(s.len() as u64).to_le_bytes());
            h.update(s.as_bytes());
        };
        part(&root);
        part(if self.show_hidden { "1" } else { "0" });
        for p in &self.hidden_patterns {
            part(p);
        }
        part("\0skip");
        for s in &self.skip {
            part(s);
        }
        h.finalize().to_hex().to_string()
    }
}

/// The file name of a share's index: the id when it is plain, else a hash of it.
pub fn file_name(id: &ShareId) -> String {
    let s = id.as_str();
    if !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        format!("{s}.redb")
    } else {
        let h = blake3::hash(s.as_bytes()).to_hex();
        format!("x-{}.redb", &h.as_str()[..32])
    }
}

/// Whether a folder (share-relative `path`, last segment `name`) is on the skip list.
pub fn is_skipped(skip: &[String], path: &str, name: &str) -> bool {
    let eq = |a: &str, b: &str| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
        } else {
            a == b
        }
    };
    skip.iter().any(|s| {
        let s = s.trim_matches('/');
        if s.contains('/') {
            eq(path, s)
                || (path.len() > s.len()
                    && path.as_bytes()[path.len() - s.len() - 1] == b'/'
                    && path.is_char_boundary(path.len() - s.len())
                    && eq(&path[path.len() - s.len()..], s))
        } else {
            eq(name, s)
        }
    })
}

fn nanos(t: gander_core::protocol::Timestamp) -> i64 {
    t.unix_timestamp_nanos()
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

// ---------------------------------------------------------------------------------------------
// The service

/// Every share's index. Cheap to share as `Arc<IndexService>`.
pub struct IndexService {
    dir: PathBuf,
    config: IndexConfig,
    shares: Mutex<HashMap<ShareId, Arc<ShareIndex>>>,
    busy: Arc<RwLock<Option<BusyFn>>>,
}

impl std::fmt::Debug for IndexService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IndexService")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl IndexService {
    /// Creates `dir` (owner-only on Linux), removes index files of shares that are no longer
    /// configured and starts a crawler for every share of `config`.
    pub fn start(dir: PathBuf, config: IndexConfig, host: &HostConfig) -> io::Result<Arc<Self>> {
        create_private_dir(&dir)?;
        let keep: HashSet<String> = host.shares.iter().map(|s| file_name(&s.id)).collect();
        if let Ok(read) = std::fs::read_dir(&dir) {
            for e in read.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".redb") && !keep.contains(&name) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let svc = Arc::new(Self {
            dir,
            config,
            shares: Mutex::new(HashMap::new()),
            busy: Arc::new(RwLock::new(None)),
        });
        svc.sync(host);
        Ok(svc)
    }

    /// Where the files are.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Installs the "a Stream session runs" check.
    pub fn set_busy(&self, busy: BusyFn) {
        *self.busy.write().unwrap_or_else(|e| e.into_inner()) = Some(busy);
    }

    /// Matches the running indexes to `config`: new shares start, removed shares stop (and their
    /// file is deleted), shares whose options changed are rebuilt. Never blocks on a crawler.
    pub fn sync(&self, config: &HostConfig) {
        let mut shares = self.shares.lock().unwrap_or_else(|e| e.into_inner());
        let wanted: HashSet<&ShareId> = config.shares.iter().map(|s| &s.id).collect();
        shares.retain(|id, idx| {
            let keep = wanted.contains(id);
            if !keep {
                idx.stop(true);
            }
            keep
        });
        for share in &config.shares {
            let key = IndexKey::of(share);
            let prev = match shares.get(&share.id) {
                Some(idx) if idx.key == key && idx.share.root == share.root => continue,
                Some(idx) => {
                    idx.stop(false);
                    idx.take_thread()
                }
                None => None,
            };
            let idx = Arc::new(ShareIndex::new(
                share.clone(),
                key,
                self.dir.join(file_name(&share.id)),
            ));
            let thread = {
                let idx = Arc::clone(&idx);
                let busy = Arc::clone(&self.busy);
                let config = self.config.clone();
                std::thread::Builder::new()
                    .name(format!("gander-index-{}", share.id))
                    .spawn(move || idx.run(prev, busy, config))
            };
            match thread {
                Ok(t) => *idx.thread.lock().unwrap_or_else(|e| e.into_inner()) = Some(t),
                Err(e) => idx.set_state(IndexState::Off {
                    reason: format!("the indexing thread could not start: {e}"),
                }),
            }
            shares.insert(share.id.clone(), idx);
        }
    }

    /// The index of a share, if it is configured.
    pub fn share(&self, id: &ShareId) -> Option<Arc<ShareIndex>> {
        self.shares
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
    }

    /// The state of a share's index (`Off` when the share is unknown).
    pub fn state(&self, id: &ShareId) -> IndexState {
        self.share(id).map_or_else(
            || IndexState::Off {
                reason: "not configured".to_owned(),
            },
            |i| i.state(),
        )
    }

    /// Whether the index of `share` answers searches under the options of `share` (it is ready
    /// and was built for exactly this root and these options).
    pub fn ready_for(&self, share: &ShareConfig) -> Option<Arc<ShareIndex>> {
        let idx = self.share(&share.id)?;
        (idx.key == IndexKey::of(share) && idx.state().is_ready()).then_some(idx)
    }

    /// The events watcher saw a change in `dir` of `share`: re-read it soon.
    pub fn dir_changed(&self, share: &ShareId, dir: &str) {
        if let Some(idx) = self.share(share) {
            idx.queue(dir.trim_matches('/'));
        }
    }

    /// Stops every crawler and waits for them (shutdown, tests).
    pub fn shutdown(&self) {
        let all: Vec<_> = self
            .shares
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .map(|(_, i)| i)
            .collect();
        for idx in &all {
            idx.stop(false);
        }
        for idx in all {
            if let Some(t) = idx.take_thread() {
                let _ = t.join();
            }
        }
    }
}

fn create_private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

// ---------------------------------------------------------------------------------------------
// One share

#[derive(Debug, Default)]
struct Ctl {
    stop: bool,
    remove_file: bool,
    pending: BTreeSet<String>,
}

/// One share's index and its crawler.
pub struct ShareIndex {
    share: ShareConfig,
    key: IndexKey,
    file: PathBuf,
    store: RwLock<Option<Arc<Store>>>,
    state: Mutex<IndexState>,
    ctl: Mutex<Ctl>,
    cv: Condvar,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl std::fmt::Debug for ShareIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShareIndex")
            .field("share", &self.share.id)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

/// Why a crawl ended early.
enum Halt {
    Stopped,
    Io(io::Error),
}

impl From<io::Error> for Halt {
    fn from(e: io::Error) -> Self {
        Halt::Io(e)
    }
}

impl ShareIndex {
    fn new(share: ShareConfig, key: IndexKey, file: PathBuf) -> Self {
        Self {
            share,
            key,
            file,
            store: RwLock::new(None),
            state: Mutex::new(IndexState::Building { count: 0 }),
            ctl: Mutex::new(Ctl::default()),
            cv: Condvar::new(),
            thread: Mutex::new(None),
        }
    }

    /// The share id.
    pub fn id(&self) -> &ShareId {
        &self.share.id
    }

    /// The current state.
    pub fn state(&self) -> IndexState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_state(&self, s: IndexState) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }

    fn ctl(&self) -> std::sync::MutexGuard<'_, Ctl> {
        self.ctl.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stop(&self, remove_file: bool) {
        let mut c = self.ctl();
        c.stop = true;
        c.remove_file |= remove_file;
        self.cv.notify_all();
    }

    fn stopped(&self) -> bool {
        self.ctl().stop
    }

    fn take_thread(&self) -> Option<JoinHandle<()>> {
        self.thread.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    fn queue(&self, dir: &str) {
        let mut c = self.ctl();
        if c.pending.len() < 10_000 {
            c.pending.insert(dir.to_owned());
        }
        self.cv.notify_all();
    }

    /// Sleeps up to `d`; returns early when stopped or (with `wake_on_pending`) when a folder
    /// was queued. `true` when stopped.
    fn sleep(&self, d: Duration, wake_on_pending: bool) -> bool {
        let deadline = Instant::now() + d;
        let mut c = self.ctl();
        loop {
            if c.stop {
                return true;
            }
            if wake_on_pending && !c.pending.is_empty() {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            c = self
                .cv
                .wait_timeout(c, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Waits while the host is busy; `Err(Stopped)` when stopped.
    fn yield_point(&self, busy: &RwLock<Option<BusyFn>>, config: &IndexConfig) -> Result<(), Halt> {
        loop {
            if self.stopped() {
                return Err(Halt::Stopped);
            }
            let is_busy = busy
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_some_and(|f| f());
            if !is_busy {
                return Ok(());
            }
            if self.sleep(config.busy_poll, false) {
                return Err(Halt::Stopped);
            }
        }
    }

    fn run(
        self: Arc<Self>,
        prev: Option<JoinHandle<()>>,
        busy: Arc<RwLock<Option<BusyFn>>>,
        config: IndexConfig,
    ) {
        if let Some(prev) = prev {
            let _ = prev.join();
        }
        if config.low_priority {
            lower_thread_priority();
        }
        let mut worker = Worker {
            idx: &self,
            busy: &busy,
            config: &config,
            count: 0,
            truncated: false,
        };
        if let Err(Halt::Io(e)) = worker.main() {
            tracing::warn!(share = %self.share.id, error = %e, "search index stopped");
            self.set_state(IndexState::Off {
                reason: format!("The index could not be written: {e}"),
            });
        }
        *self.store.write().unwrap_or_else(|e| e.into_inner()) = None;
        if self.ctl().remove_file {
            let _ = std::fs::remove_file(&self.file);
        }
    }

    fn store(&self) -> Option<Arc<Store>> {
        self.store.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Ranks the index rows below `folder` (share-relative, stored spelling; `""` is the root)
    /// that match `q`. `None` when the index is not ready or the folder is not indexed (inside
    /// a skipped folder): the caller walks instead.
    pub fn search(&self, q: &IndexQuery<'_>) -> Option<Ranked> {
        let IndexState::Ready { truncated, .. } = self.state() else {
            return None;
        };
        let store = self.store()?;
        match self.rank(&store, q) {
            Ok(Some(mut r)) => {
                r.truncated = truncated;
                Some(r)
            }
            Ok(None) => None,
            Err(e) => {
                tracing::debug!(share = %self.share.id, error = %e, "search index query failed");
                None
            }
        }
    }

    fn rank(&self, store: &Store, q: &IndexQuery<'_>) -> io::Result<Option<Ranked>> {
        let tx = store.db.begin_read().map_err(db_err)?;
        let dirs = tx.open_table(store::DIRS).map_err(db_err)?;
        if dirs.get(q.folder).map_err(db_err)?.is_none() {
            return Ok(None);
        }
        drop(dirs);
        let entries = tx.open_table(store::ENTRIES).map_err(db_err)?;
        let after = q.filters.modified_after.map(nanos);
        let before = q.filters.modified_before.map(nanos);
        let mut heap: BinaryHeap<Cand> = BinaryHeap::new();
        let mut matched = 0u64;
        let mut scanned = 0u64;
        let mut timed_out = false;
        let want = q.want.max(1);
        let mut visit = |key: &[u8], value: &[u8]| -> bool {
            scanned += 1;
            if scanned.is_multiple_of(4096) && Instant::now() >= q.deadline {
                timed_out = true;
                return false;
            }
            let Some(row) = Row::decode(value) else {
                return true;
            };
            let Some(relevance) = q.query.relevance(row.folded) else {
                return true;
            };
            if q.filters.kind.is_some_and(|k| k != row.kind) {
                return true;
            }
            if after.is_some_and(|t| row.mtime <= t) || before.is_some_and(|t| row.mtime >= t) {
                return true;
            }
            let Some((parent, name)) = store::split_key(key) else {
                return true;
            };
            if !q.filters.types.is_empty() {
                if row.kind != EntryKind::File {
                    return true;
                }
                match TypeGroup::of_name(name) {
                    Some(g) if q.filters.types.contains(&g) => {}
                    _ => return true,
                }
            }
            matched += 1;
            let cand = Cand {
                sort: q.sort,
                relevance,
                folded: row.folded.to_owned(),
                mtime: i128::from(row.mtime),
                size: row.size,
                path: store::child_path(parent, name),
            };
            if heap.len() < want {
                heap.push(cand);
            } else if heap.peek().is_some_and(|worst| cand < *worst) {
                heap.pop();
                heap.push(cand);
            }
            true
        };
        let mut scan = |lo: &[u8], hi: Option<&[u8]>| -> io::Result<bool> {
            let iter = match hi {
                Some(hi) => entries.range(lo..hi),
                None => entries.range(lo..),
            }
            .map_err(db_err)?;
            for item in iter {
                let (k, v) = item.map_err(db_err)?;
                if !visit(k.value(), v.value()) {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        if q.folder.is_empty() {
            scan(&[], None)?;
        } else {
            let (lo, hi) = store::children_range(q.folder);
            if scan(&lo, Some(&hi))? {
                let (lo, hi) = store::below_range(q.folder);
                scan(&lo, Some(&hi))?;
            }
        }
        let paths = heap.into_sorted_vec().into_iter().map(|c| c.path).collect();
        Ok(Some(Ranked {
            paths,
            matched,
            timed_out,
            truncated: false,
        }))
    }
}

/// One search on a share's index.
#[derive(Debug)]
pub struct IndexQuery<'a> {
    /// The folder searched (share-relative, `""` for the root).
    pub folder: &'a str,
    /// The words.
    pub query: &'a NameQuery,
    /// The filters (applied to the stored values; the caller checks the live entry again).
    pub filters: &'a SearchFilters,
    /// The order.
    pub sort: SearchSort,
    /// How many of the best candidates to return.
    pub want: usize,
    /// Stop scanning at this time (the answer is then `timed_out`).
    pub deadline: Instant,
}

/// The best candidates of a query, best first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    /// Share-relative paths (stored spelling), at most `want`. UNTRUSTED: resolve each.
    pub paths: Vec<String>,
    /// Rows that matched in all (may exceed `paths.len()`).
    pub matched: u64,
    /// The scan stopped at the deadline.
    pub timed_out: bool,
    /// The index stopped at its entry cap.
    pub truncated: bool,
}

#[derive(Debug)]
struct Cand {
    sort: SearchSort,
    relevance: gander_core::search::Relevance,
    folded: String,
    mtime: i128,
    size: u64,
    path: String,
}

impl Cand {
    fn keys(&self) -> SortKeys<'_> {
        SortKeys {
            relevance: self.relevance,
            folded: &self.folded,
            mtime: self.mtime,
            size: self.size,
            path: &self.path,
        }
    }
}

impl PartialEq for Cand {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Cand {}
impl PartialOrd for Cand {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Cand {
    /// Better is smaller (the heap's top is the worst kept candidate).
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        compare_hits(self.sort, &self.keys(), &other.keys())
    }
}

// ---------------------------------------------------------------------------------------------
// The crawler

struct Worker<'a> {
    idx: &'a ShareIndex,
    busy: &'a RwLock<Option<BusyFn>>,
    config: &'a IndexConfig,
    /// Entries in the store (as of the last commit, plus rows queued since).
    count: u64,
    truncated: bool,
}

impl Worker<'_> {
    fn main(&mut self) -> Result<(), Halt> {
        let idx = self.idx;
        // The share's folder may be missing for a while (a drive not mounted yet).
        loop {
            match ShareRoot::from_config(&idx.share) {
                Ok(_) => break,
                Err(e) => {
                    tracing::debug!(share = %idx.share.id, error = %e, "share folder not available for indexing");
                    idx.set_state(IndexState::Off {
                        reason: "The shared folder is not available.".to_owned(),
                    });
                    if idx.sleep(self.config.retry, false) {
                        return Err(Halt::Stopped);
                    }
                }
            }
        }
        let store = Arc::new(Store::open(&idx.file, &idx.key.binding())?);
        *idx.store.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&store));
        let meta = store.meta()?;
        self.count = store.count()?;
        self.truncated = meta.truncated;
        if meta.complete {
            self.ready();
            self.refresh(&store)?;
        } else {
            self.full_crawl(&store)?;
        }
        let mut next_refresh = Instant::now() + self.config.refresh;
        loop {
            let wait = next_refresh.saturating_duration_since(Instant::now());
            if idx.sleep(wait, true) {
                return Err(Halt::Stopped);
            }
            let pending = std::mem::take(&mut idx.ctl().pending);
            if !pending.is_empty() {
                let root = self.root()?;
                for dir in pending {
                    self.idx.yield_point(self.busy, self.config)?;
                    self.reread(&store, &root, &dir)?;
                }
                self.ready();
            }
            if Instant::now() >= next_refresh {
                self.refresh(&store)?;
                next_refresh = Instant::now() + self.config.refresh;
            }
        }
    }

    fn root(&self) -> Result<ShareRoot, Halt> {
        ShareRoot::from_config(&self.idx.share).map_err(Halt::Io)
    }

    fn ready(&self) {
        self.idx.set_state(IndexState::Ready {
            count: self.count,
            truncated: self.truncated,
        });
    }

    fn full_crawl(&mut self, store: &Store) -> Result<(), Halt> {
        let started = Instant::now();
        store.clear()?;
        self.count = 0;
        self.truncated = false;
        self.idx.set_state(IndexState::Building { count: 0 });
        let root = self.root()?;
        let mtime = root
            .resolve(b"")
            .ok()
            .and_then(|r| r.stat().ok())
            .map_or(0, |e| nanos(e.mtime));
        let mut batch = Batch {
            dirs: vec![(String::new(), mtime)],
            ..Default::default()
        };
        self.crawl(store, &root, String::new(), &mut batch, true)?;
        batch.complete = Some(true);
        batch.truncated = Some(self.truncated);
        self.count = store.apply(&batch, true)?;
        tracing::info!(
            share = %self.idx.share.id,
            entries = self.count,
            truncated = self.truncated,
            ms = started.elapsed().as_millis() as u64,
            "search index built"
        );
        self.ready();
        Ok(())
    }

    /// Breadth-first from `start` (whose `dirs` row the caller queued), committing every
    /// `config.batch` rows; the caller commits the rest.
    fn crawl(
        &mut self,
        store: &Store,
        root: &ShareRoot,
        start: String,
        batch: &mut Batch,
        building: bool,
    ) -> Result<(), Halt> {
        let idx = self.idx;
        let skip = &idx.key.skip;
        let mut queue = std::collections::VecDeque::from([start]);
        while let Some(dir) = queue.pop_front() {
            idx.yield_point(self.busy, self.config)?;
            let Ok(resolved) = root.resolve(dir.as_bytes()) else {
                continue;
            };
            let Ok(all) = root.enumerate(&resolved) else {
                continue;
            };
            for e in all.entries {
                if self.count >= self.config.max_entries {
                    self.truncated = true;
                    return Ok(());
                }
                let row = Row {
                    kind: e.kind,
                    size: e.size,
                    mtime: nanos(e.mtime),
                    folded: fold(&e.name),
                };
                batch
                    .rows
                    .push((store::entry_key(&dir, &e.name), row.encode()));
                self.count += 1;
                if e.kind == EntryKind::Dir && !e.attrs.link {
                    let p = store::child_path(&dir, &e.name);
                    if !is_skipped(skip, &p, &e.name) {
                        batch.dirs.push((p.clone(), row.mtime));
                        queue.push_back(p);
                    }
                }
            }
            if batch.len() >= self.config.batch {
                self.count = store.apply(&std::mem::take(batch), false)?;
                if building {
                    idx.set_state(IndexState::Building { count: self.count });
                }
            }
        }
        Ok(())
    }

    /// Re-reads every indexed folder whose mtime changed.
    fn refresh(&mut self, store: &Store) -> Result<(), Halt> {
        let started = Instant::now();
        let Ok(root) = self.root() else {
            // The folder is gone for now; keep the index and try at the next refresh.
            return Ok(());
        };
        let mut reread = 0u64;
        let dirs = store.dirs()?;
        let total = dirs.len();
        for (path, stored) in dirs {
            self.idx.yield_point(self.busy, self.config)?;
            let now = root
                .resolve(path.as_bytes())
                .ok()
                .and_then(|r| r.stat().ok());
            if now.is_some_and(|e| nanos(e.mtime) == stored) {
                continue;
            }
            reread += 1;
            self.reread(store, &root, &path)?;
        }
        tracing::debug!(
            share = %self.idx.share.id,
            folders = total,
            reread,
            ms = started.elapsed().as_millis() as u64,
            "search index refreshed"
        );
        self.ready();
        Ok(())
    }

    /// Brings one indexed folder's children up to date (new sub-folders are crawled, vanished
    /// ones removed with everything below them).
    fn reread(&mut self, store: &Store, root: &ShareRoot, dir: &str) -> Result<(), Halt> {
        if store.dir_mtime(dir)?.is_none() {
            return Ok(());
        }
        let mut batch = Batch::default();
        let listing = root
            .resolve(dir.as_bytes())
            .ok()
            .and_then(|r| Some((r.stat().ok()?, root.enumerate(&r).ok()?)));
        let Some((me, all)) = listing else {
            if !dir.is_empty() {
                batch.remove_trees.push(dir.to_owned());
                self.count = store.apply(&batch, true)?;
            }
            return Ok(());
        };
        let idx = self.idx;
        let skip = &idx.key.skip;
        let old: HashMap<String, EntryKind> = store.children(dir)?.into_iter().collect();
        let mut seen = HashSet::new();
        let mut new_dirs = Vec::new();
        for e in &all.entries {
            seen.insert(e.name.as_str());
            let p = store::child_path(dir, &e.name);
            let was = old.get(&e.name).copied();
            let descend =
                e.kind == EntryKind::Dir && !e.attrs.link && !is_skipped(skip, &p, &e.name);
            // A folder that became a file or a link loses what was below it.
            if was == Some(EntryKind::Dir) && !descend {
                batch.remove_trees.push(p.clone());
            }
            if was.is_none() && self.count >= self.config.max_entries {
                self.truncated = true;
                continue;
            }
            let row = Row {
                kind: e.kind,
                size: e.size,
                mtime: nanos(e.mtime),
                folded: fold(&e.name),
            };
            batch
                .rows
                .push((store::entry_key(dir, &e.name), row.encode()));
            if was.is_none() {
                self.count += 1;
            }
            if descend && store.dir_mtime(&p)?.is_none() {
                batch.dirs.push((p.clone(), row.mtime));
                new_dirs.push(p);
            }
        }
        for (name, kind) in &old {
            if seen.contains(name.as_str()) {
                continue;
            }
            let p = store::child_path(dir, name);
            if *kind == EntryKind::Dir {
                batch.remove_trees.push(p);
            } else {
                batch.remove_rows.push(store::entry_key(dir, name));
            }
        }
        batch.dirs.push((dir.to_owned(), nanos(me.mtime)));
        self.count = store.apply(&batch, true)?;
        for p in new_dirs {
            let mut batch = Batch::default();
            self.crawl(store, root, p, &mut batch, false)?;
            batch.truncated = self.truncated.then_some(true);
            self.count = store.apply(&batch, true)?;
        }
        Ok(())
    }
}

/// Puts the calling thread at the lowest priority it may set without privileges. Failures are
/// ignored: the crawl still works, only at normal priority.
pub fn lower_thread_priority() {
    #[cfg(target_os = "linux")]
    // SAFETY: plain syscalls on the calling thread's own id; no memory is passed.
    unsafe {
        let tid = libc::gettid();
        if libc::setpriority(libc::PRIO_PROCESS, tid as libc::id_t, 19) != 0 {
            tracing::debug!("could not lower the index thread's CPU priority");
        }
        // IOPRIO_WHO_PROCESS = 1 (a thread id is accepted), IOPRIO_CLASS_IDLE = 3 << 13.
        if libc::syscall(
            libc::SYS_ioprio_set,
            1 as libc::c_int,
            tid,
            (3 << 13) as libc::c_int,
        ) != 0
        {
            tracing::debug!("could not move the index thread to the idle I/O class");
        }
    }
    #[cfg(windows)]
    // SAFETY: the pseudo-handle of the calling thread; no memory is passed.
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        if SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) == 0 {
            tracing::debug!("could not put the index thread in background mode");
        }
    }
}

#[cfg(test)]
mod tests;
