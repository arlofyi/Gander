// SPDX-License-Identifier: Apache-2.0
//! The on-disk half of a share's name index: one redb file per share.
//!
//! # Tables
//!
//! - `entries`: key `parent \0 name` (bytes; `parent` is the share-relative protocol path of the
//!   folder, empty for the share root), value [`Row`]: kind, size, mtime and the folded name. The
//!   `\0` makes a folder's direct children one contiguous key range (`parent\0` up to
//!   `parent\x01`) and everything below it another (`parent/` up to `parent0`): paths never hold
//!   a NUL, and `\0` sorts before `/`.
//! - `dirs`: key the share-relative path of every folder whose children are indexed (the root is
//!   `""`), value its mtime in Unix nanoseconds when it was last read. The refresh re-reads only
//!   folders whose mtime moved. Folders on the skip list are rows in `entries` but not in `dirs`.
//! - `meta`: `schema` (must be [`SCHEMA`]), `binding` (hash of the share options the index was
//!   built under, see [`super::IndexKey`]), `complete` (1 once a full crawl ended) and
//!   `truncated` (1 when the entry cap stopped it).
//!
//! The file is a cache. A file that does not open, has another schema or another binding is
//! deleted and rebuilt; it never holds file contents.

use std::io;
use std::path::{Path, PathBuf};

use gander_core::protocol::files::EntryKind;
use redb::{
    Database, Durability, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition,
};

/// The schema of the file; another value means "delete and rebuild".
pub const SCHEMA: u64 = 1;

pub(super) const ENTRIES: TableDefinition<'static, &[u8], &[u8]> = TableDefinition::new("entries");
pub(super) const DIRS: TableDefinition<'static, &str, i64> = TableDefinition::new("dirs");
const META: TableDefinition<'static, &str, &[u8]> = TableDefinition::new("meta");

pub(super) fn db_err(e: impl Into<redb::Error>) -> io::Error {
    io::Error::other(e.into())
}

/// One indexed entry as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// File or folder.
    pub kind: EntryKind,
    /// Size in bytes (0 for folders).
    pub size: u64,
    /// Modification time, Unix nanoseconds (clamped to `i64`).
    pub mtime: i64,
    /// [`gander_core::search::fold`] of the name.
    pub folded: String,
}

impl Row {
    /// `[kind u8][size u64 LE][mtime i64 LE][folded UTF-8]`.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(17 + self.folded.len());
        out.push(u8::from(self.kind == EntryKind::Dir));
        out.extend_from_slice(&self.size.to_le_bytes());
        out.extend_from_slice(&self.mtime.to_le_bytes());
        out.extend_from_slice(self.folded.as_bytes());
        out
    }

    /// The fields without copying the folded name; `None` for a value this code did not write.
    pub fn decode(bytes: &[u8]) -> Option<RowRef<'_>> {
        if bytes.len() < 17 || bytes[0] > 1 {
            return None;
        }
        Some(RowRef {
            kind: if bytes[0] == 1 {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            size: u64::from_le_bytes(bytes[1..9].try_into().ok()?),
            mtime: i64::from_le_bytes(bytes[9..17].try_into().ok()?),
            folded: std::str::from_utf8(&bytes[17..]).ok()?,
        })
    }
}

/// A decoded [`Row`] borrowing the folded name.
#[derive(Debug, Clone, Copy)]
pub struct RowRef<'a> {
    /// File or folder.
    pub kind: EntryKind,
    /// Size in bytes.
    pub size: u64,
    /// Unix nanoseconds.
    pub mtime: i64,
    /// The folded name.
    pub folded: &'a str,
}

/// The `entries` key of `name` in folder `parent`.
pub fn entry_key(parent: &str, name: &str) -> Vec<u8> {
    let mut k = Vec::with_capacity(parent.len() + 1 + name.len());
    k.extend_from_slice(parent.as_bytes());
    k.push(0);
    k.extend_from_slice(name.as_bytes());
    k
}

/// Splits an `entries` key into `(parent, name)`.
pub fn split_key(key: &[u8]) -> Option<(&str, &str)> {
    let i = key.iter().position(|b| *b == 0)?;
    Some((
        std::str::from_utf8(&key[..i]).ok()?,
        std::str::from_utf8(&key[i + 1..]).ok()?,
    ))
}

/// The share-relative path of a child.
pub fn child_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// `(parent, name)` of a share-relative path (`None` for the root).
pub fn parent_and_name(path: &str) -> Option<(&str, &str)> {
    if path.is_empty() {
        return None;
    }
    Some(match path.rfind('/') {
        Some(i) => (&path[..i], &path[i + 1..]),
        None => ("", path),
    })
}

/// The key range of a folder's direct children: `[dir\0, dir\x01)`.
pub fn children_range(dir: &str) -> (Vec<u8>, Vec<u8>) {
    let mut lo = dir.as_bytes().to_vec();
    lo.push(0);
    let mut hi = dir.as_bytes().to_vec();
    hi.push(1);
    (lo, hi)
}

/// The key range of everything strictly below `dir` (not its direct children):
/// `[dir/, dir0)`. For the root (`""`) it is everything that is not a root child: `["", ...)`
/// is handled by the caller, which scans the whole table instead.
pub fn below_range(dir: &str) -> (Vec<u8>, Vec<u8>) {
    let mut lo = dir.as_bytes().to_vec();
    lo.push(b'/');
    let mut hi = dir.as_bytes().to_vec();
    hi.push(b'0');
    (lo, hi)
}

/// What the meta table says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meta {
    /// A full crawl ended.
    pub complete: bool,
    /// The entry cap stopped the crawl.
    pub truncated: bool,
}

/// An open index file.
#[derive(Debug)]
pub struct Store {
    pub(super) db: Database,
    path: PathBuf,
}

impl Store {
    /// Opens the file for `binding`, or deletes it and starts an empty one when it cannot be
    /// opened, has another schema or another binding. The caller must make sure no other `Store`
    /// of this file is open in the process (redb refuses a second open).
    pub fn open(path: &Path, binding: &str) -> io::Result<Self> {
        match Self::try_open(path, binding) {
            Ok(Some(s)) => return Ok(s),
            Ok(None) => tracing::info!(file = %path.display(), "search index is stale, rebuilding"),
            Err(e) => {
                tracing::warn!(file = %path.display(), error = %e, "search index unusable, rebuilding")
            }
        }
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        Self::try_open(path, binding)?
            .ok_or_else(|| io::Error::other("a new index file has the wrong binding"))
    }

    /// `Ok(None)`: the file opened but belongs to another schema or binding.
    fn try_open(path: &Path, binding: &str) -> io::Result<Option<Self>> {
        let db = Database::create(path).map_err(db_err)?;
        let tx = db.begin_write().map_err(db_err)?;
        let fresh;
        {
            let mut meta = tx.open_table(META).map_err(db_err)?;
            let schema = meta
                .get("schema")
                .map_err(db_err)?
                .map(|v| v.value().to_vec());
            let bound = meta
                .get("binding")
                .map_err(db_err)?
                .map(|v| v.value().to_vec());
            fresh = schema.is_none() && bound.is_none();
            if fresh {
                meta.insert("schema", SCHEMA.to_le_bytes().as_slice())
                    .map_err(db_err)?;
                meta.insert("binding", binding.as_bytes()).map_err(db_err)?;
            } else if schema.as_deref() != Some(SCHEMA.to_le_bytes().as_slice())
                || bound.as_deref() != Some(binding.as_bytes())
            {
                drop(meta);
                tx.abort().map_err(db_err)?;
                drop(db);
                return Ok(None);
            }
            tx.open_table(ENTRIES).map_err(db_err)?;
            tx.open_table(DIRS).map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(Some(Self {
            db,
            path: path.to_owned(),
        }))
    }

    /// The file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The meta flags.
    pub fn meta(&self) -> io::Result<Meta> {
        let tx = self.db.begin_read().map_err(db_err)?;
        let meta = tx.open_table(META).map_err(db_err)?;
        let flag = |k: &str| -> io::Result<bool> {
            Ok(meta
                .get(k)
                .map_err(db_err)?
                .is_some_and(|v| v.value() == [1]))
        };
        Ok(Meta {
            complete: flag("complete")?,
            truncated: flag("truncated")?,
        })
    }

    /// Number of entries.
    pub fn count(&self) -> io::Result<u64> {
        let tx = self.db.begin_read().map_err(db_err)?;
        let t = tx.open_table(ENTRIES).map_err(db_err)?;
        t.len().map_err(db_err)
    }

    /// Empties the entry and folder tables and clears the flags (a full crawl starts over).
    pub fn clear(&self) -> io::Result<()> {
        let tx = self.db.begin_write().map_err(db_err)?;
        tx.delete_table(ENTRIES).map_err(db_err)?;
        tx.delete_table(DIRS).map_err(db_err)?;
        tx.open_table(ENTRIES).map_err(db_err)?;
        tx.open_table(DIRS).map_err(db_err)?;
        {
            let mut meta = tx.open_table(META).map_err(db_err)?;
            meta.remove("complete").map_err(db_err)?;
            meta.remove("truncated").map_err(db_err)?;
        }
        tx.commit().map_err(db_err)
    }

    /// Applies `batch` in one transaction. `durable` makes the commit survive a crash (the end of
    /// a crawl, a re-read); intermediate crawl batches are not, a crash only costs a rebuild.
    pub fn apply(&self, batch: &Batch, durable: bool) -> io::Result<u64> {
        let mut tx = self.db.begin_write().map_err(db_err)?;
        if !durable {
            tx.set_durability(Durability::None).map_err(db_err)?;
        }
        let count;
        {
            let mut entries = tx.open_table(ENTRIES).map_err(db_err)?;
            let mut dirs = tx.open_table(DIRS).map_err(db_err)?;
            for path in &batch.remove_trees {
                remove_tree(&mut entries, &mut dirs, path)?;
            }
            for key in &batch.remove_rows {
                entries.remove(key.as_slice()).map_err(db_err)?;
            }
            for (key, row) in &batch.rows {
                entries
                    .insert(key.as_slice(), row.as_slice())
                    .map_err(db_err)?;
            }
            for (path, mtime) in &batch.dirs {
                dirs.insert(path.as_str(), *mtime).map_err(db_err)?;
            }
            count = entries.len().map_err(db_err)?;
        }
        if batch.complete.is_some() || batch.truncated.is_some() {
            let mut meta = tx.open_table(META).map_err(db_err)?;
            if let Some(c) = batch.complete {
                meta.insert("complete", [u8::from(c)].as_slice())
                    .map_err(db_err)?;
            }
            if let Some(t) = batch.truncated {
                meta.insert("truncated", [u8::from(t)].as_slice())
                    .map_err(db_err)?;
            }
        }
        tx.commit().map_err(db_err)?;
        Ok(count)
    }

    /// The stored mtime of a folder whose children are indexed (`None`: not indexed).
    pub fn dir_mtime(&self, path: &str) -> io::Result<Option<i64>> {
        let tx = self.db.begin_read().map_err(db_err)?;
        let t = tx.open_table(DIRS).map_err(db_err)?;
        Ok(t.get(path).map_err(db_err)?.map(|v| v.value()))
    }

    /// Every indexed folder with its stored mtime, in key order.
    pub fn dirs(&self) -> io::Result<Vec<(String, i64)>> {
        let tx = self.db.begin_read().map_err(db_err)?;
        let t = tx.open_table(DIRS).map_err(db_err)?;
        let mut out = Vec::new();
        for item in t.iter().map_err(db_err)? {
            let (k, v) = item.map_err(db_err)?;
            out.push((k.value().to_owned(), v.value()));
        }
        Ok(out)
    }

    /// The direct children of `dir` as `(name, kind)`.
    pub fn children(&self, dir: &str) -> io::Result<Vec<(String, EntryKind)>> {
        let tx = self.db.begin_read().map_err(db_err)?;
        let t = tx.open_table(ENTRIES).map_err(db_err)?;
        let (lo, hi) = children_range(dir);
        let mut out = Vec::new();
        for item in t.range(lo.as_slice()..hi.as_slice()).map_err(db_err)? {
            let (k, v) = item.map_err(db_err)?;
            if let (Some((_, name)), Some(row)) = (split_key(k.value()), Row::decode(v.value())) {
                out.push((name.to_owned(), row.kind));
            }
        }
        Ok(out)
    }
}

/// Removes `path` (a share-relative path) and everything below it from both tables.
fn remove_tree(
    entries: &mut redb::Table<'_, &[u8], &[u8]>,
    dirs: &mut redb::Table<'_, &str, i64>,
    path: &str,
) -> io::Result<()> {
    if let Some((parent, name)) = parent_and_name(path) {
        entries
            .remove(entry_key(parent, name).as_slice())
            .map_err(db_err)?;
    }
    let (lo, hi) = children_range(path);
    entries
        .retain_in(lo.as_slice()..hi.as_slice(), |_, _| false)
        .map_err(db_err)?;
    if path.is_empty() {
        entries.retain(|_, _| false).map_err(db_err)?;
        dirs.retain(|_, _| false).map_err(db_err)?;
        return Ok(());
    }
    let (lo, hi) = below_range(path);
    entries
        .retain_in(lo.as_slice()..hi.as_slice(), |_, _| false)
        .map_err(db_err)?;
    dirs.remove(path).map_err(db_err)?;
    let lo = format!("{path}/");
    let hi = format!("{path}0");
    dirs.retain_in(lo.as_str()..hi.as_str(), |_, _| false)
        .map_err(db_err)?;
    Ok(())
}

/// Changes applied in one transaction, in this order: trees removed, rows removed, rows and
/// folders written, flags set.
#[derive(Debug, Default)]
pub struct Batch {
    /// Share-relative paths removed with everything below them.
    pub remove_trees: Vec<String>,
    /// Single `entries` keys removed.
    pub remove_rows: Vec<Vec<u8>>,
    /// `entries` rows written (key, encoded [`Row`]).
    pub rows: Vec<(Vec<u8>, Vec<u8>)>,
    /// `dirs` rows written.
    pub dirs: Vec<(String, i64)>,
    /// Sets `complete`.
    pub complete: Option<bool>,
    /// Sets `truncated`.
    pub truncated: Option<bool>,
}

impl Batch {
    /// Whether nothing would change.
    pub fn is_empty(&self) -> bool {
        self.remove_trees.is_empty()
            && self.remove_rows.is_empty()
            && self.rows.is_empty()
            && self.dirs.is_empty()
            && self.complete.is_none()
            && self.truncated.is_none()
    }

    /// Rows and folders queued (what a crawl batch is sized by).
    pub fn len(&self) -> usize {
        self.rows.len() + self.dirs.len() + self.remove_trees.len() + self.remove_rows.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: EntryKind, folded: &str) -> Vec<u8> {
        Row {
            kind,
            size: 7,
            mtime: 42,
            folded: folded.to_owned(),
        }
        .encode()
    }

    #[test]
    fn rows_round_trip() {
        let r = Row {
            kind: EntryKind::Dir,
            size: 0,
            mtime: -5,
            folded: "\u{e9}t\u{e9}".to_owned(),
        };
        let bytes = r.encode();
        let d = Row::decode(&bytes).unwrap();
        assert_eq!(
            (d.kind, d.size, d.mtime, d.folded),
            (r.kind, 0, -5, r.folded.as_str())
        );
        assert!(Row::decode(&bytes[..10]).is_none());
        let mut bad = bytes.clone();
        bad[0] = 9;
        assert!(Row::decode(&bad).is_none());
    }

    #[test]
    fn keys_and_ranges() {
        assert_eq!(split_key(&entry_key("a/b", "c")), Some(("a/b", "c")));
        assert_eq!(split_key(&entry_key("", "c")), Some(("", "c")));
        assert_eq!(parent_and_name("a/b/c"), Some(("a/b", "c")));
        assert_eq!(parent_and_name("c"), Some(("", "c")));
        assert_eq!(parent_and_name(""), None);
        // Direct children sort before deeper rows and apart from a sibling prefix.
        let mut keys = [
            entry_key("a", "x"),
            entry_key("a/b", "y"),
            entry_key("a-b", "z"),
            entry_key("a", "w"),
        ];
        keys.sort();
        assert_eq!(keys[0], entry_key("a", "w"));
        assert_eq!(keys[1], entry_key("a", "x"));
        let (lo, hi) = children_range("a");
        assert!(keys[..2].iter().all(|k| *k >= lo && *k < hi));
        assert!(keys[2..].iter().all(|k| !(*k >= lo && *k < hi)));
        let (lo, hi) = below_range("a");
        let below: Vec<_> = keys.iter().filter(|k| **k >= lo && **k < hi).collect();
        assert_eq!(below, vec![&entry_key("a/b", "y")]);
    }

    #[test]
    fn open_apply_remove_and_rebind() {
        let dir = std::env::temp_dir().join(format!("gander-idx-{}", ulid::Ulid::new()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.redb");
        {
            let s = Store::open(&file, "one").unwrap();
            let mut b = Batch::default();
            for (p, n, k) in [
                ("", "a", EntryKind::Dir),
                ("a", "b", EntryKind::Dir),
                ("a/b", "f.txt", EntryKind::File),
                ("a", "g.txt", EntryKind::File),
                ("", "a-b", EntryKind::File),
            ] {
                b.rows.push((entry_key(p, n), row(k, n)));
            }
            b.dirs = vec![("".into(), 1), ("a".into(), 2), ("a/b".into(), 3)];
            b.complete = Some(true);
            assert_eq!(s.apply(&b, true).unwrap(), 5);
            assert!(s.meta().unwrap().complete);
            assert_eq!(s.dir_mtime("a").unwrap(), Some(2));
            let mut names: Vec<_> = s.children("a").unwrap().into_iter().map(|c| c.0).collect();
            names.sort();
            assert_eq!(names, vec!["b", "g.txt"]);
            let b = Batch {
                remove_trees: vec!["a".into()],
                ..Default::default()
            };
            assert_eq!(s.apply(&b, true).unwrap(), 1, "only a-b is left");
            assert_eq!(s.dirs().unwrap(), vec![(String::new(), 1)]);
        }
        {
            // Same binding: kept.
            let s = Store::open(&file, "one").unwrap();
            assert_eq!(s.count().unwrap(), 1);
        }
        {
            // Another binding: rebuilt empty.
            let s = Store::open(&file, "two").unwrap();
            assert_eq!(s.count().unwrap(), 0);
            assert!(!s.meta().unwrap().complete);
        }
        // A file that is not a database is replaced.
        std::fs::write(&file, b"not a database at all").unwrap();
        let s = Store::open(&file, "two").unwrap();
        assert_eq!(s.count().unwrap(), 0);
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
