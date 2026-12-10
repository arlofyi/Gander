// SPDX-License-Identifier: Apache-2.0
//! `GET /v1/shares/{share}/search` answered from an index: the Windows Search index (WP-66),
//! GNOME LocalSearch for `scope=content` on Linux, or the host's own name index (S1,
//! [`crate::index`]); and the per-share `search: "indexed"` advertisement.
//!
//! # Order
//!
//! A first page tries Windows Search (when the folder is crawled), then, for `scope=content` on
//! Linux, LocalSearch (when the folder is inside its indexed folders), then the host's own name
//! index (when it is ready for the share and the folder is indexed), then the walk. A cursor
//! continues the source that made it (`i1.` Windows Search, `l1.` LocalSearch, `n1.` the own
//! index, `s1.` the walk); when that source can no longer answer, the walk starts over.
//!
//! # When the index is used
//!
//! A search is answered from the index when the folder being searched is inside the indexer's
//! crawl scope and nothing goes wrong on the way. Otherwise (folder not crawled, the Windows
//! Search service stopped, any COM or provider error, search text the SQL builder refuses) the
//! caller falls back to the bounded walk, so the answer is the same kind of answer, only slower and
//! name-only. `via` in the response says which one produced it. The index is never asked to do
//! anything that changes it.
//!
//! # Every path the index returns is untrusted
//!
//! The index is a database somebody else keeps: rows can be stale, can name files that were
//! replaced by a junction since, or can sit in a folder the share hides. A row is turned into a
//! result like this and only like this:
//!
//! 1. [`gander_core::search::relative_to`] strips the searched folder's own path (the one the
//!    path resolver reported for the OPEN handle, never a string joined from the phone's input)
//!    and returns the rest; a row not below the folder is dropped.
//! 2. The rest is split into segments and appended to the searched folder's share-relative path,
//!    which gives a share-relative protocol path. The path is then resolved by
//!    [`ShareRoot::resolve`]: every segment from the share root, `ValidatedPath` rules (no `..`,
//!    no `:` so no alternate data streams, no reserved names, no trailing dots), `hidden_patterns`,
//!    reparse points of a denied class refused (junctions and symlinks, even ones that point
//!    inside the share), 8.3 aliases refused, and the final handle checked to be inside the root.
//!    Whatever does not resolve is dropped, not reported.
//! 3. Each ancestor below the searched folder and the item itself must pass the listing filter
//!    (`ListFilter::keeps`): hidden and system entries unless the share shows them, and the
//!    always-omitted names. So the index finds exactly what a listing would have shown.
//! 4. The entry (size, times, flags, name) comes from the handle, not from the index, so a stale
//!    row cannot lie about a file; for a name search the stored name must match the words, so a
//!    renamed file does not match its old name, and the filters (`kind`, `type`, modification
//!    times) are checked on that entry.
//!
//! The same steps run for every source: a LocalSearch `file://` URI is decoded and must lie
//! below the folder's real path ([`crate::index::localsearch::relative_rest`]); a row of the own
//! index is a share-relative path that must lie below the searched folder. Both then go through
//! [`Mapper`] exactly like a Windows Search row.
//!
//! Permissions are the same as the walk's: `list` on the share, checked before this module runs.
//!
//! # Paging
//!
//! The cursor is `<source>.<tag>.<offset>` (`i1`, `l1` or `n1`): `offset` is how many index rows
//! (ranked rows for the own index) were consumed, and `tag` binds it to the source, share, folder,
//! text, scope, filters and sort of the query that made it (a cursor of another query is
//! `bad_request`). A page reads at most [`MAX_SCAN_ROWS`] rows and stops early at 2 s;
//! then the answer is `partial` and carries a cursor. `partial` is also set while the indexer still
//! has items to crawl, and when the result list reaches [`MAX_OFFSET`] rows. A walk cursor (`s1.`)
//! always continues the walk. An index cursor whose index is no longer usable starts the walk over;
//! clients that merge by path (the Android client does) lose nothing.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use gander_core::error::ErrorCode;
use gander_core::path::{ListFilter, ListedEntry};
use gander_core::protocol::ShareId;
use gander_core::protocol::files::{EntryKind, SearchResponse, SearchVia};
use gander_core::protocol::host::SearchCapability;
use gander_core::search::{
    IndexScope, MAX_OFFSET, MAX_SCAN_ROWS, NameQuery, SearchFilters, SearchScope, SearchSort,
    build_sql_sorted, check_needle, contains_expression, fold, relative_to,
};
use gander_win::path::ShareRoot;

use crate::index::localsearch::{Coverage, relative_rest, search_terms};

use super::{ApiState, Opened, Requester, RootKey, bad_request};
use crate::server::ApiError;

/// How long a share's "is it indexed" answer is reused for `/shares` and `/me`.
const STATUS_TTL: Duration = Duration::from_secs(30);

/// Why the index could not answer. Never shown to the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexFailure(pub String);

impl std::fmt::Display for IndexFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What the indexer says about a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexStatus {
    /// The folder is in the crawl scope.
    pub crawled: bool,
    /// The indexer still has items to crawl.
    pub catching_up: bool,
}

/// How a query on the index ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexRun {
    /// The indexer still has items to crawl.
    pub catching_up: bool,
    /// Rows consumed after `skip` (those the visitor took and those without a usable value).
    pub consumed: u64,
    /// The visitor refused a row, so there are more.
    pub stopped: bool,
}

/// The search index as the API uses it: [`WindowsSearch`] in production, a fake in tests.
pub trait IndexBackend: Send + Sync + std::fmt::Debug {
    /// Whether `dir` is crawled (read-only).
    fn status(&self, dir: &IndexScope) -> Result<IndexStatus, IndexFailure>;

    /// Runs `sql` against the index when `dir` is crawled (`Ok(None)` when it is not) and feeds
    /// the `System.ItemUrl` of each row after the first `skip` to `visit`: `Continue` takes the
    /// row, `Break` leaves it unconsumed and stops.
    fn run(
        &self,
        dir: &IndexScope,
        sql: &str,
        skip: u64,
        visit: &mut dyn FnMut(&str) -> ControlFlow<()>,
    ) -> Result<Option<IndexRun>, IndexFailure>;
}

/// The Windows Search service through `gander_win::search`. Each call opens its own session on
/// the calling thread (inside a `ComScope`), so it is called from the blocking pool.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsSearch;

impl IndexBackend for WindowsSearch {
    fn status(&self, dir: &IndexScope) -> Result<IndexStatus, IndexFailure> {
        let session =
            gander_win::search::IndexSession::open().map_err(|e| IndexFailure(e.to_string()))?;
        let crawled = session
            .is_in_scope(dir)
            .map_err(|e| IndexFailure(e.to_string()))?;
        Ok(IndexStatus {
            crawled,
            catching_up: session.backlog().is_some_and(|b| b.is_catching_up()),
        })
    }

    fn run(
        &self,
        dir: &IndexScope,
        sql: &str,
        skip: u64,
        visit: &mut dyn FnMut(&str) -> ControlFlow<()>,
    ) -> Result<Option<IndexRun>, IndexFailure> {
        let session =
            gander_win::search::IndexSession::open().map_err(|e| IndexFailure(e.to_string()))?;
        if !session
            .is_in_scope(dir)
            .map_err(|e| IndexFailure(e.to_string()))?
        {
            return Ok(None);
        }
        let catching_up = session.backlog().is_some_and(|b| b.is_catching_up());
        let end = session
            .query(sql, skip, visit)
            .map_err(|e| IndexFailure(e.to_string()))?;
        Ok(Some(IndexRun {
            catching_up,
            consumed: end.consumed,
            stopped: end.stopped,
        }))
    }
}

// ---------------------------------------------------------------------------------------------
// Cursor

/// Which index made a cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// Windows Search (`i1.`).
    Windows,
    /// GNOME LocalSearch (`l1.`).
    Local,
    /// The host's own name index (`n1.`).
    Own,
}

impl Source {
    const fn prefix(self) -> &'static str {
        match self {
            Source::Windows => "i1.",
            Source::Local => "l1.",
            Source::Own => "n1.",
        }
    }
}

/// A parsed `<source>.<tag>.<offset>` cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IndexCursor {
    pub(super) source: Source,
    tag: String,
    offset: u64,
}

fn bad_cursor() -> ApiError {
    bad_request("The cursor is not valid for this search.")
}

fn source_of(cursor: &str) -> Option<Source> {
    [Source::Windows, Source::Local, Source::Own]
        .into_iter()
        .find(|s| cursor.starts_with(s.prefix()))
}

/// Whether `cursor` is an index cursor (the walk's start with `s1.`).
pub(super) fn is_index_cursor(cursor: &str) -> bool {
    source_of(cursor).is_some()
}

/// Parses an index cursor.
pub(super) fn parse_cursor(cursor: &str) -> Result<IndexCursor, ApiError> {
    let source = source_of(cursor).ok_or_else(bad_cursor)?;
    let rest = &cursor[source.prefix().len()..];
    let (tag, offset) = rest.split_once('.').ok_or_else(bad_cursor)?;
    if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad_cursor());
    }
    if offset.is_empty() || offset.len() > 12 || !offset.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad_cursor());
    }
    Ok(IndexCursor {
        source,
        tag: tag.to_owned(),
        offset: offset.parse().map_err(|_| bad_cursor())?,
    })
}

/// What a cursor is bound to besides the share and folder.
#[derive(Debug, Clone, Copy)]
pub(super) struct Binding<'a> {
    pub needle: &'a str,
    pub scope: SearchScope,
    pub filters: &'a SearchFilters,
    pub sort: SearchSort,
}

/// Binds a cursor to the query it continues.
fn cursor_tag(source: Source, share: &ShareId, path: &str, b: &Binding<'_>) -> String {
    let mut h = blake3::Hasher::new();
    h.update(b"gander-search-index-v2\0");
    let filters = b.filters.tag();
    for part in [
        source.prefix(),
        share.as_str(),
        path,
        b.needle,
        b.scope.as_str(),
        filters.as_str(),
        b.sort.as_str(),
    ] {
        h.update(&(part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    }
    h.finalize().to_hex().as_str()[..16].to_owned()
}

/// The offset a cursor carries for `source` and `tag` (0 without a cursor).
fn start_offset(cursor: Option<&IndexCursor>, source: Source, tag: &str) -> Result<u64, ApiError> {
    match cursor {
        Some(c) if c.source != source || c.tag != tag => Err(bad_cursor()),
        Some(c) => Ok(c.offset),
        None => Ok(0),
    }
}

// ---------------------------------------------------------------------------------------------
// Mapping a row to a result

/// What one share-relative path turned out to be: the stored name and the entry from its handle,
/// or `None` when the resolver or the listing filter refuses it.
type Checked = Option<(String, ListedEntry)>;

/// Turns the untrusted tail of an index URL into a visible, resolved entry, remembering the
/// verdict for every path prefix so a folder with many hits is checked once.
pub(super) struct Mapper<'a> {
    root: &'a ShareRoot,
    /// The searched folder's share-relative segments.
    base: Vec<String>,
    /// Verdict per share-relative path, as built (index spelling).
    seen: HashMap<String, Checked>,
}

impl<'a> Mapper<'a> {
    pub(super) fn new(root: &'a ShareRoot, base: Vec<String>) -> Self {
        Self {
            root,
            base,
            seen: HashMap::new(),
        }
    }

    /// The share-relative path (in the stored spelling) and the entry for `rest`, the part of an
    /// index URL below the searched folder; `None` when any step is refused.
    pub(super) fn map(&mut self, rest: &str) -> Option<(String, ListedEntry)> {
        let segments: Vec<&str> = rest.split('/').collect();
        let mut path = self.base.join("/");
        let mut shown = path.clone();
        let mut dir: Vec<&str> = self.base.iter().map(String::as_str).collect();
        let last = segments.len() - 1;
        for (i, seg) in segments.iter().enumerate() {
            // An empty segment (`a//b`, a trailing slash) is never a real path; the resolver
            // would refuse it too, this just avoids the work.
            if seg.is_empty() {
                return None;
            }
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(seg);
            let checked = match self.seen.get(&path) {
                Some(c) => c.clone(),
                None => {
                    let c = self.check(&path, &dir);
                    self.seen.insert(path.clone(), c.clone());
                    c
                }
            };
            let (stored, entry) = checked?;
            if !shown.is_empty() {
                shown.push('/');
            }
            shown.push_str(&stored);
            if i == last {
                return Some((shown, entry));
            }
            if entry.kind != EntryKind::Dir {
                return None;
            }
            dir.push(seg);
        }
        None
    }

    /// Resolve `path` (steps 1 to 8 of the path resolver), stat it through its handle and apply
    /// the listing filter for its parent directory `dir`.
    fn check(&self, path: &str, dir: &[&str]) -> Checked {
        let resolved = self.root.resolve(path.as_bytes()).ok()?;
        let entry = resolved.stat().ok()?;
        let filter = ListFilter {
            show_hidden: self.root.show_hidden(),
            hidden: self.root.hidden_patterns(),
            dir,
        };
        filter
            .keeps(&entry.name, &entry.attrs)
            .then(|| (entry.name.clone(), entry))
    }
}

// ---------------------------------------------------------------------------------------------
// The search

/// One search request, after the handler parsed and authorised it.
pub(super) struct Query<'a> {
    pub api: &'a ApiState,
    pub who: &'a Requester,
    pub opened: &'a Opened,
    /// The text, trimmed and lower-cased.
    pub needle: &'a str,
    /// The words of the text, folded.
    pub words: &'a NameQuery,
    pub scope: SearchScope,
    pub filters: &'a SearchFilters,
    pub sort: SearchSort,
    pub limit: usize,
    /// The index cursor, when the request carried one (of any source).
    pub cursor: Option<&'a IndexCursor>,
    pub deadline: Instant,
}

impl Query<'_> {
    fn binding(&self) -> Binding<'_> {
        Binding {
            needle: self.needle,
            scope: self.scope,
            filters: self.filters,
            sort: self.sort,
        }
    }

    fn tag(&self, source: Source) -> String {
        cursor_tag(
            source,
            &self.opened.share.id,
            &self.opened.resolved.path().to_protocol_string(),
            &self.binding(),
        )
    }

    /// The cursor's offset for `source`; `bad_request` for a cursor of another query.
    fn skip(&self, source: Source) -> Result<u64, ApiError> {
        start_offset(self.cursor, source, &self.tag(source))
    }

    fn collector(&self, check_name: bool) -> Collector<'_> {
        Collector {
            mapper: Mapper::new(
                &self.opened.root,
                self.opened.resolved.path().segments().to_vec(),
            ),
            words: check_name.then_some(self.words),
            filters: self.filters,
            limit: self.limit,
            hits: Vec::new(),
        }
    }

    fn respond(
        &self,
        hits: Vec<(String, ListedEntry)>,
        partial: bool,
        next_cursor: Option<String>,
        via: SearchVia,
    ) -> SearchResponse {
        let entries = self.api.with_decorator(self.who, &self.opened.share, |d| {
            hits.iter()
                .map(|(p, e)| {
                    let mut entry = d.entry(e);
                    entry.path = Some(p.clone());
                    entry
                })
                .collect()
        });
        SearchResponse {
            entries,
            partial,
            next_cursor,
            via: Some(via),
            content_unavailable: false,
        }
    }

    fn too_deep(&self, via: SearchVia) -> SearchResponse {
        self.respond(Vec::new(), true, None, via)
    }
}

/// Maps untrusted candidate paths to visible entries and applies the name check and the filters
/// to the entry from the handle.
struct Collector<'a> {
    mapper: Mapper<'a>,
    /// Check that the stored name matches these words (`None`: the index matched the text).
    words: Option<&'a NameQuery>,
    filters: &'a SearchFilters,
    limit: usize,
    hits: Vec<(String, ListedEntry)>,
}

impl Collector<'_> {
    fn full(&self) -> bool {
        self.hits.len() >= self.limit
    }

    /// Offers the part of a candidate path below the searched folder.
    fn offer(&mut self, rest: &str) {
        let Some((shown, entry)) = self.mapper.map(rest) else {
            return;
        };
        if self.words.is_some_and(|w| !w.matches(&fold(&entry.name))) {
            return;
        }
        if !self.filters.keeps(&entry.name, entry.kind, entry.mtime) {
            return;
        }
        self.hits.push((shown, entry));
    }

    /// The hits, in the source's order.
    fn into_hits(self) -> Vec<(String, ListedEntry)> {
        self.hits
    }
}

/// Windows Search's answer, or `Ok(None)` when another source has to answer.
pub(super) fn search(q: &Query<'_>) -> Result<Option<SearchResponse>, ApiError> {
    let Some(backend) = q.api.index.as_deref() else {
        return Ok(None);
    };
    if check_needle(q.needle).is_err() {
        return Ok(None);
    }
    // The folder's real path, from the handle the resolver opened.
    let Ok(dir_path) = q.opened.resolved.final_path() else {
        return Ok(None);
    };
    let Some(dir_text) = dir_path.to_str() else {
        return Ok(None);
    };
    let Ok(dir) = IndexScope::for_dir(dir_text) else {
        return Ok(None);
    };

    let tag = q.tag(Source::Windows);
    let skip = q.skip(Source::Windows)?;
    if skip >= MAX_OFFSET {
        return Ok(Some(q.too_deep(SearchVia::Index)));
    }
    let Ok(sql) = build_sql_sorted(&dir, q.needle, q.scope, q.sort, skip + MAX_SCAN_ROWS + 1)
    else {
        return Ok(None);
    };

    // A name search checks the stored name itself: `LIKE` is only the prefilter (it over-matches
    // `_` in older dialects and a renamed file may still be in the index under its old name). A
    // content search trusts the index for the text, and still filters by name when there was no
    // searchable word and the statement fell back to names only.
    let check_name = match q.scope {
        SearchScope::Name => true,
        SearchScope::Content => contains_expression(q.needle).is_none(),
    };
    let mut col = q.collector(check_name);
    let mut scanned = 0u64;
    let mut out_of_budget = false;
    let mut visit = |url: &str| -> ControlFlow<()> {
        if col.full() {
            // One row past the page: there is more.
            return ControlFlow::Break(());
        }
        if scanned >= MAX_SCAN_ROWS || (scanned > 0 && Instant::now() >= q.deadline) {
            out_of_budget = true;
            return ControlFlow::Break(());
        }
        scanned += 1;
        if let Some(rest) = relative_to(url, &dir) {
            col.offer(rest);
        }
        ControlFlow::Continue(())
    };
    let run = match backend.run(&dir, &sql, skip, &mut visit) {
        Ok(Some(run)) => run,
        Ok(None) => return Ok(None),
        Err(e) => {
            tracing::debug!(error = %e, "Windows Search is not usable, walking instead");
            return Ok(None);
        }
    };

    let next_offset = skip + run.consumed;
    let more = run.stopped;
    let too_deep = more && next_offset >= MAX_OFFSET;
    let partial = out_of_budget || too_deep || run.catching_up;
    let next_cursor =
        (more && !too_deep).then(|| format!("{}{tag}.{next_offset}", Source::Windows.prefix()));
    Ok(Some(q.respond(
        col.into_hits(),
        partial,
        next_cursor,
        SearchVia::Index,
    )))
}

/// The host's own name index's answer, or `Ok(None)` when it is not ready for this share or
/// does not cover the folder (inside a skipped folder).
pub(super) fn search_own(q: &Query<'_>) -> Result<Option<SearchResponse>, ApiError> {
    let Some(service) = q.api.name_index.as_deref() else {
        return Ok(None);
    };
    let Some(idx) = service.ready_for(&q.opened.share) else {
        return Ok(None);
    };
    let tag = q.tag(Source::Own);
    let skip = q.skip(Source::Own)?;
    if skip >= MAX_OFFSET {
        return Ok(Some(q.too_deep(SearchVia::Index)));
    }
    let folder = q.opened.resolved.path().to_protocol_string();
    // Room for candidates the resolver refuses; the cursor continues past them either way.
    let want = (skip as usize)
        .saturating_add(q.limit.saturating_mul(2))
        .saturating_add(16);
    let Some(ranked) = idx.search(&crate::index::IndexQuery {
        folder: &folder,
        query: q.words,
        filters: q.filters,
        sort: q.sort,
        want,
        deadline: q.deadline,
    }) else {
        return Ok(None);
    };
    let prefix = format!("{folder}/");
    let mut col = q.collector(true);
    let mut consumed = 0u64;
    for p in ranked.paths.iter().skip(skip as usize) {
        if col.full() {
            break;
        }
        consumed += 1;
        let rest = if folder.is_empty() {
            Some(p.as_str())
        } else {
            p.strip_prefix(&prefix)
        };
        if let Some(rest) = rest {
            col.offer(rest);
        }
    }
    let next_offset = skip + consumed;
    let more = next_offset < ranked.matched;
    let too_deep = more && next_offset >= MAX_OFFSET;
    let partial = ranked.timed_out || ranked.truncated || too_deep;
    let next_cursor =
        (more && !too_deep).then(|| format!("{}{tag}.{next_offset}", Source::Own.prefix()));
    Ok(Some(q.respond(
        col.into_hits(),
        partial,
        next_cursor,
        SearchVia::Index,
    )))
}

/// Rows asked from LocalSearch per run.
const LOCAL_PAGE: u64 = 500;

/// GNOME LocalSearch's answer for `scope=content`, or `Ok(None)` when it is not available, does
/// not cover the folder, the text has no searchable word or the first run fails.
pub(super) fn search_local(q: &Query<'_>) -> Result<Option<SearchResponse>, ApiError> {
    if q.scope != SearchScope::Content {
        return Ok(None);
    }
    let Some(ls) = q.api.localsearch.as_deref() else {
        return Ok(None);
    };
    let Ok(dir) = q.opened.resolved.final_path() else {
        return Ok(None);
    };
    if ls.coverage(&dir) != Coverage::Covered {
        return Ok(None);
    }
    let terms = search_terms(q.needle);
    if terms.is_empty() {
        return Ok(None);
    }
    let tag = q.tag(Source::Local);
    let skip = q.skip(Source::Local)?;
    if skip >= MAX_OFFSET {
        return Ok(Some(q.too_deep(SearchVia::Localsearch)));
    }
    let mut col = q.collector(false);
    let mut consumed = 0u64;
    let mut stopped = false;
    let mut exhausted = false;
    let mut out_of_budget = false;
    'pages: loop {
        let rows = match ls.query(&terms, LOCAL_PAGE as u32, skip + consumed) {
            Ok(rows) => rows,
            Err(e) if consumed == 0 => {
                tracing::debug!(error = %e, "localsearch failed, searching names instead");
                return Ok(None);
            }
            Err(e) => {
                tracing::debug!(error = %e, "localsearch failed mid-search");
                out_of_budget = true;
                break;
            }
        };
        let n = rows.len() as u64;
        for path in rows {
            if col.full() {
                stopped = true;
                break 'pages;
            }
            consumed += 1;
            if let Some(rest) = relative_rest(&dir, &path) {
                col.offer(&rest);
            }
        }
        if n < LOCAL_PAGE {
            exhausted = true;
            break;
        }
        if consumed >= MAX_SCAN_ROWS || Instant::now() >= q.deadline {
            out_of_budget = true;
            break;
        }
    }
    let next_offset = skip + consumed;
    let more = stopped || !exhausted;
    let too_deep = more && next_offset >= MAX_OFFSET;
    let partial = out_of_budget || too_deep;
    let next_cursor =
        (more && !too_deep).then(|| format!("{}{tag}.{next_offset}", Source::Local.prefix()));
    Ok(Some(q.respond(
        col.into_hits(),
        partial,
        next_cursor,
        SearchVia::Localsearch,
    )))
}

// ---------------------------------------------------------------------------------------------
// The capability

/// The folder a share's root is, in the plain `C:\...` form the index is asked about.
fn root_scope(root: &ShareRoot) -> Option<IndexScope> {
    let canonical = root.canonical_root();
    let text = canonical.to_str()?;
    IndexScope::for_dir(text.strip_prefix(r"\\?\").unwrap_or(text)).ok()
}

impl ApiState {
    /// What `search` this share offers: [`SearchCapability::Indexed`] when the host's own name
    /// index is ready for it or its root is in the Windows Search crawl scope, else the bounded
    /// walk. Cached for [`STATUS_TTL`]. Blocking (COM):
    /// call from the blocking pool.
    pub(super) fn share_search(
        &self,
        share: &gander_core::config::ShareConfig,
    ) -> SearchCapability {
        if self
            .name_index
            .as_deref()
            .is_some_and(|n| n.ready_for(share).is_some())
        {
            return SearchCapability::Indexed;
        }
        let Some(backend) = self.index.as_deref() else {
            return SearchCapability::Substring;
        };
        let key = RootKey::of(share);
        if let Some((k, at, indexed)) = self
            .index_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&share.id)
            && *k == key
            && at.elapsed() < STATUS_TTL
        {
            return capability(*indexed);
        }
        let indexed = match self.root_of(share).ok().as_deref().and_then(root_scope) {
            Some(scope) => match backend.status(&scope) {
                Ok(s) => s.crawled,
                Err(e) => {
                    tracing::debug!(error = %e, share = %share.id, "Windows Search status unavailable");
                    false
                }
            },
            None => false,
        };
        self.index_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(share.id.clone(), (key, Instant::now(), indexed));
        capability(indexed)
    }
}

fn capability(indexed: bool) -> SearchCapability {
    if indexed {
        SearchCapability::Indexed
    } else {
        SearchCapability::Substring
    }
}

/// The error for a `scope` value that is neither `name` nor `content`.
pub(super) fn bad_scope() -> ApiError {
    ApiError::new(ErrorCode::BadRequest, "scope must be name or content.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(needle: &str, scope: SearchScope) -> (SearchFilters, String, SearchScope) {
        (SearchFilters::default(), needle.to_owned(), scope)
    }

    fn tag(source: Source, share: &str, path: &str, needle: &str, scope: SearchScope) -> String {
        let (filters, needle, scope) = binding(needle, scope);
        cursor_tag(
            source,
            &ShareId::from(share),
            path,
            &Binding {
                needle: &needle,
                scope,
                filters: &filters,
                sort: SearchSort::Relevance,
            },
        )
    }

    #[test]
    fn cursor_round_trip() {
        let t = tag(Source::Windows, "shr_1", "a/b", "needle", SearchScope::Name);
        assert_eq!(t.len(), 16);
        let c = parse_cursor(&format!("i1.{t}.1234")).unwrap();
        assert_eq!(
            (c.source, c.tag.as_str(), c.offset),
            (Source::Windows, t.as_str(), 1234)
        );
        assert_eq!(
            parse_cursor(&format!("n1.{t}.0")).unwrap().source,
            Source::Own
        );
        assert_eq!(
            parse_cursor(&format!("l1.{t}.7")).unwrap().source,
            Source::Local
        );
        assert!(is_index_cursor("i1.x"));
        assert!(is_index_cursor("n1.x"));
        assert!(!is_index_cursor("s1.a.1"));
        // A cursor of one source is refused by another.
        assert!(start_offset(Some(&c), Source::Own, &t).is_err());
        assert_eq!(start_offset(Some(&c), Source::Windows, &t).unwrap(), 1234);
    }

    #[test]
    fn cursor_tag_binds_every_part() {
        let base = tag(Source::Windows, "shr_1", "a", "n", SearchScope::Name);
        assert_ne!(base, tag(Source::Own, "shr_1", "a", "n", SearchScope::Name));
        assert_ne!(
            base,
            tag(Source::Windows, "shr_2", "a", "n", SearchScope::Name)
        );
        assert_ne!(
            base,
            tag(Source::Windows, "shr_1", "b", "n", SearchScope::Name)
        );
        assert_ne!(
            base,
            tag(Source::Windows, "shr_1", "a", "m", SearchScope::Name)
        );
        assert_ne!(
            base,
            tag(Source::Windows, "shr_1", "a", "n", SearchScope::Content)
        );
        // Parts cannot be shifted into each other.
        assert_ne!(
            tag(Source::Windows, "shr_1", "ab", "c", SearchScope::Name),
            tag(Source::Windows, "shr_1", "a", "bc", SearchScope::Name)
        );
        // Filters and sort are bound too.
        let filters = SearchFilters {
            kind: Some(EntryKind::File),
            ..Default::default()
        };
        let b = |filters: &SearchFilters, sort| {
            cursor_tag(
                Source::Own,
                &ShareId::from("s"),
                "",
                &Binding {
                    needle: "n",
                    scope: SearchScope::Name,
                    filters,
                    sort,
                },
            )
        };
        let plain = b(&SearchFilters::default(), SearchSort::Relevance);
        assert_ne!(plain, b(&filters, SearchSort::Relevance));
        assert_ne!(plain, b(&SearchFilters::default(), SearchSort::Name));
    }

    #[test]
    fn bad_cursors() {
        for bad in [
            "",
            "i1.",
            "i1.0123456789abcdef",
            "i1.0123456789abcdef.",
            "i1.0123456789abcdef.x",
            "i1.0123456789abcdef.-1",
            "i1.0123456789abcdef.1.2",
            "i1.0123456789abcde.1",
            "i1.0123456789abcdeg.1",
            "i1.0123456789abcdef.1234567890123",
            "s1.0123456789abcdef.1",
            "n2.0123456789abcdef.1",
        ] {
            assert!(parse_cursor(bad).is_err(), "{bad:?}");
        }
    }
}
