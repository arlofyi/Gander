// SPDX-License-Identifier: Apache-2.0
//! Tests of the Linux resolver: every vector of `protocol/test-vectors/paths.json` (Windows-only
//! vectors either assert what Linux does instead or are skipped with the reason printed), the
//! step-7 check against a deliberately broken resolver, listing semantics, and a proptest fuzz
//! invariant. Fixtures live in fresh directories under the system temp dir and are removed on
//! drop. Symlinks need no privilege on Linux, so no vector may skip for lack of one.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use gander_core::path::{HiddenPatterns, RejectReason, ResolveError};
use gander_core::protocol::files::{EntryFlag, EntryKind, ListQuery};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use serde_json::Value;

use super::ShareRoot;

// ----------------------------------------------------------------------------------------------
// Fixture helpers
// ----------------------------------------------------------------------------------------------

/// A temp directory `base` holding the share `root` and an `outside` directory with a secret.
struct TempShare {
    base: PathBuf,
    root: PathBuf,
    outside: PathBuf,
}

impl TempShare {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!(
            "gander-linux-path-{}-{}-{tag}",
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), b"SECRET OUTSIDE THE SHARE").unwrap();
        Self {
            base,
            root,
            outside,
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        rel.split('/').fold(self.root.clone(), |p, s| p.join(s))
    }

    fn file(&self, rel: &str, content: &[u8]) {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    fn share<S: AsRef<str>>(&self, show_hidden: bool, patterns: &[S]) -> ShareRoot {
        ShareRoot::open(
            &self.root,
            show_hidden,
            HiddenPatterns::new(patterns).unwrap(),
        )
        .unwrap()
    }
}

impl Drop for TempShare {
    fn drop(&mut self) {
        // remove_dir_all removes symlinks without following them.
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// Creates a FIFO with `mkfifo` (no libc call needed in the test).
fn mkfifo(path: &Path) {
    let st = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("mkfifo");
    assert!(st.success(), "mkfifo failed");
}

/// Expands the template tokens of `protocol/test-vectors/README.md` into bytes.
fn expand(s: &str, ts: &TempShare, same: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find("{{") {
        out.extend_from_slice(&rest.as_bytes()[..start]);
        let end = rest[start..].find("}}").expect("unterminated token") + start;
        let token = &rest[start + 2..end];
        out.extend(expand_token(token, ts, same));
        rest = &rest[end + 2..];
    }
    out.extend_from_slice(rest.as_bytes());
    out
}

fn quoted(t: &str) -> (&str, &str) {
    let a = t.find('\'').unwrap();
    let b = t[a + 1..].find('\'').unwrap() + a + 1;
    (&t[a + 1..b], &t[b + 1..])
}

fn expand_token(token: &str, ts: &TempShare, same: Option<&[u8]>) -> Vec<u8> {
    if let Some(t) = token.strip_prefix("segment:") {
        let (ch, tail) = quoted(t);
        let n: usize = tail.trim_start_matches('*').parse().unwrap();
        return ch.repeat(n).into_bytes();
    }
    if let Some(t) = token.strip_prefix("repeat:") {
        let (s, tail) = quoted(t);
        let n: usize = tail.trim_start_matches(',').parse().unwrap();
        return s.repeat(n).into_bytes();
    }
    if let Some(t) = token.strip_prefix("bytes:") {
        return t
            .split(',')
            .map(|b| u8::from_str_radix(b.trim().trim_start_matches("0x"), 16).unwrap())
            .collect();
    }
    match token {
        "outside" => ts.outside.as_os_str().as_bytes().to_vec(),
        "root" => ts.root.as_os_str().as_bytes().to_vec(),
        "same" => same.expect("{{same}} outside a fixture").to_vec(),
        other => panic!("unknown template token {other}"),
    }
}

fn expand_str(s: &str, ts: &TempShare, same: &[u8]) -> String {
    String::from_utf8(expand(s, ts, Some(same))).unwrap()
}

fn strs(v: Option<&Value>) -> Vec<&str> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

#[derive(Debug)]
enum Outcome {
    Pass,
    Skip(String),
    Fail(String),
}

/// What the fixture builder produced, for the post-resolve checks.
#[derive(Default)]
struct Built {
    /// Share-relative path -> content of each created file.
    files: BTreeMap<String, Vec<u8>>,
    patterns: Vec<String>,
}

fn build_fixture(v: &Value, ts: &TempShare, input: &[u8]) -> Result<Built, String> {
    let fx = &v["fixture"];
    let mut built = Built::default();
    for d in strs(fx.get("dirs")) {
        fs::create_dir_all(ts.path(&expand_str(d, ts, input))).map_err(|e| e.to_string())?;
    }
    for f in strs(fx.get("files")) {
        let rel = expand_str(f, ts, input);
        let content = format!("content of {rel}").into_bytes();
        let p = ts.path(&rel);
        fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&p, &content).map_err(|e| format!("create {rel}: {e}"))?;
        built.files.insert(rel, content);
    }
    for f in strs(fx.get("fifos")) {
        mkfifo(&ts.path(f));
    }
    // Symlinks, and junctions as their Linux counterpart: a directory symlink.
    let links = fx
        .get("symlinks")
        .and_then(Value::as_array)
        .into_iter()
        .chain(fx.get("junctions").and_then(Value::as_array))
        .flatten();
    for s in links {
        let name = s["name"].as_str().unwrap();
        let target = PathBuf::from(OsStr::from_bytes(&expand(
            s["target"].as_str().unwrap(),
            ts,
            Some(input),
        )));
        let link = ts.path(name);
        fs::create_dir_all(link.parent().unwrap()).map_err(|e| e.to_string())?;
        symlink(&target, &link).map_err(|e| format!("symlink {name}: {e}"))?;
    }
    if fx.get("reparse").is_some() {
        return Err(
            "SKIP:Windows reparse tag (cloud files, WOF, app execution alias): no Linux \
                    equivalent"
                .into(),
        );
    }
    // `attrs` are Windows attributes; Linux has none (hidden = dot-file), so the vector runs
    // without them: the plain file must still resolve.
    if let Some(share) = fx.get("share") {
        built.patterns = strs(share.get("hidden_patterns"))
            .into_iter()
            .map(str::to_owned)
            .collect();
    }
    Ok(built)
}

/// What a Windows-only vector means on Linux: `None` runs it as written, `Some(expect)`
/// overrides the expected outcome (`"ok"` or a reject reason).
fn linux_override(id: &str) -> Option<&'static str> {
    match id {
        // Linux filesystems are case-sensitive: `README.md` is not `readme.md`.
        "case-insensitive-hit" => Some("not_found"),
        // No 8.3 aliases on Linux: the alias simply does not exist.
        "short-name-8dot3" => Some("not_found"),
        _ => None,
    }
}

fn run_vector(v: &Value) -> Outcome {
    let id = v["id"].as_str().unwrap();
    let ts = TempShare::new(id);
    let input = expand(v["input"].as_str().unwrap(), &ts, None);
    let built = match build_fixture(v, &ts, &input) {
        Ok(b) => b,
        Err(e) => {
            return match e.strip_prefix("SKIP:") {
                Some(why) => Outcome::Skip(why.to_owned()),
                None => Outcome::Fail(format!("fixture: {e}")),
            };
        }
    };
    let share = ts.share(false, &built.patterns);
    let result = share.resolve(&input);
    let (expect, reason) = match linux_override(id) {
        Some("ok") => ("ok", None),
        Some(r) => ("reject", Some(r)),
        None => (v["expect"].as_str().unwrap(), v["reason"].as_str()),
    };
    match (expect, result) {
        ("ok", Ok(resolved)) => check_ok(v, &ts, &built, &input, resolved),
        ("ok", Err(e)) => Outcome::Fail(format!("expected ok, got {e}")),
        ("reject", Ok(_)) => Outcome::Fail("expected reject, got ok".into()),
        ("reject", Err(e)) => {
            let want = reason.unwrap();
            match e.reason() {
                Some(got) if got.as_str() == want => Outcome::Pass,
                _ => Outcome::Fail(format!("expected {want}, got {e}")),
            }
        }
        (other, _) => Outcome::Fail(format!("unknown expect {other}")),
    }
}

fn check_ok(
    v: &Value,
    ts: &TempShare,
    built: &Built,
    input: &[u8],
    resolved: super::Resolved,
) -> Outcome {
    let input = String::from_utf8_lossy(input);
    let rel = input.trim_end_matches('/');
    if rel.is_empty() {
        return if resolved.kind() == EntryKind::Dir {
            Outcome::Pass
        } else {
            Outcome::Fail("root is not a dir".into())
        };
    }
    // Exact match: Linux names are case-sensitive.
    let Some(content) = built.files.get(rel) else {
        return if resolved.kind() == EntryKind::Dir {
            Outcome::Pass
        } else {
            Outcome::Fail("expected a directory".into())
        };
    };
    let stored_name = rel.rsplit('/').next().unwrap();
    if resolved.name() != stored_name {
        return Outcome::Fail(format!(
            "name {:?} is not the stored {stored_name:?}",
            resolved.name()
        ));
    }
    if v["fixture"].get("race").is_some() {
        // Swap the parent for a symlink to the outside after resolve returned, then read via the
        // handle: it must still be the original file.
        fs::write(ts.outside.join("a.txt"), b"OUTSIDE").unwrap();
        let dir = ts.root.join("dir");
        fs::rename(&dir, ts.root.join("dir_old")).unwrap();
        symlink(&ts.outside, &dir).unwrap();
        // The broken, path-based reader now really sees the outside file.
        assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"OUTSIDE");
    }
    let mut got = Vec::new();
    if let Err(e) = resolved.into_file().read_to_end(&mut got) {
        return Outcome::Fail(format!("read via handle: {e}"));
    }
    if &got != content {
        return Outcome::Fail("content read via the handle differs".into());
    }
    Outcome::Pass
}

/// The resolver the spec forbids: join the protocol path onto the root as a string and open it
/// with a normal (link-following) open.
fn broken_resolve(root: &Path, protocol_path: &str) -> std::io::Result<fs::File> {
    fs::File::open(format!("{}/{protocol_path}", root.display()))
}

// ----------------------------------------------------------------------------------------------
// Tests
// ----------------------------------------------------------------------------------------------

#[test]
fn vectors_from_paths_json() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocol/test-vectors/paths.json");
    let doc: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let vectors = doc["vectors"].as_array().unwrap();
    let (mut pass, mut skip, mut fail) = (0, 0, Vec::new());
    let mut posix = 0;
    for v in vectors {
        let id = v["id"].as_str().unwrap();
        if v["platform"].as_str() == Some("posix") {
            posix += 1;
        }
        match run_vector(v) {
            Outcome::Pass => {
                pass += 1;
                println!("PASS     {id}");
            }
            Outcome::Skip(why) => {
                skip += 1;
                println!("SKIPPED  {id}: {why}");
            }
            Outcome::Fail(why) => {
                println!("FAIL     {id}: {why}");
                fail.push(format!("{id}: {why}"));
            }
        }
    }
    println!(
        "paths.json on Linux: {} vectors, {pass} passed, {skip} skipped, {} failed",
        vectors.len(),
        fail.len()
    );
    assert!(fail.is_empty(), "failed vectors:\n{}", fail.join("\n"));
    assert!(posix >= 3, "the POSIX vectors are missing from paths.json");
    // Only Windows reparse-tag fixtures may skip on Linux.
    for v in vectors {
        let id = v["id"].as_str().unwrap();
        if v["fixture"].get("reparse").is_none() {
            let got = run_vector(v);
            assert!(
                matches!(got, Outcome::Pass),
                "{id} must not be skipped: {got:?}"
            );
        }
    }
}

#[test]
fn escaped_check_catches_broken_resolver() {
    let ts = TempShare::new("escaped");
    symlink(&ts.outside, ts.root.join("link")).unwrap();
    ts.file("inside.txt", b"in");
    let share = ts.share::<&str>(false, &[]);

    // The real resolver refuses the symlink at step 6c.
    let err = share.resolve(b"link/secret.txt").unwrap_err();
    assert_eq!(err.reason(), Some(RejectReason::ReparsePoint));

    // A deliberately broken resolver: string join + a following open. Step 7 must catch it,
    // through the symlink and through a joined `..`.
    for bad in ["link/secret.txt", "../outside/secret.txt"] {
        let broken = broken_resolve(&ts.root, bad).unwrap();
        let err = share.verify_within_root(broken.as_fd()).unwrap_err();
        assert_eq!(err.reason(), Some(RejectReason::Escaped), "{bad}");
        // The broken resolver did read outside data: the check is what stopped it.
        let mut leaked = String::new();
        (&broken).read_to_string(&mut leaked).unwrap();
        assert_eq!(leaked, "SECRET OUTSIDE THE SHARE");
    }
    assert!(RejectReason::Escaped.is_bug());

    // A legitimate handle passes, as does the root itself.
    let ok = fs::File::open(ts.root.join("inside.txt")).unwrap();
    share.verify_within_root(ok.as_fd()).unwrap();
    let root = share.resolve(b"").unwrap();
    share.verify_within_root(root.handle()).unwrap();

    // A sibling whose name extends the root's name is outside (prefix + separator rule).
    let sibling_dir = ts.base.join("root2");
    fs::create_dir_all(&sibling_dir).unwrap();
    fs::write(sibling_dir.join("x.txt"), b"x").unwrap();
    let sibling = fs::File::open(sibling_dir.join("x.txt")).unwrap();
    assert_eq!(
        share
            .verify_within_root(sibling.as_fd())
            .unwrap_err()
            .reason(),
        Some(RejectReason::Escaped)
    );
}

#[test]
fn root_may_be_a_symlink_resolved_once() {
    let ts = TempShare::new("rootlink");
    ts.file("a.txt", b"a");
    let link = ts.base.join("rootlink");
    symlink(&ts.root, &link).unwrap();
    let share = ShareRoot::open(&link, false, HiddenPatterns::default()).unwrap();
    let canonical = share.canonical_root();
    assert!(canonical.is_absolute());
    assert!(canonical.ends_with("root"), "{}", canonical.display());
    assert_eq!(canonical, fs::canonicalize(&ts.root).unwrap());
    let a = share.resolve(b"a.txt").unwrap();
    assert_eq!(a.name(), "a.txt");
    assert_eq!(
        a.final_path().unwrap(),
        fs::canonicalize(ts.root.join("a.txt")).unwrap()
    );
    // A file is not a share root.
    assert!(ShareRoot::open(&ts.root.join("a.txt"), false, HiddenPatterns::default()).is_err());
}

#[test]
fn special_files_and_magic_links_are_refused() {
    let ts = TempShare::new("special");
    mkfifo(&ts.root.join("pipe"));
    symlink("/proc/self/fd", ts.root.join("fds")).unwrap();
    symlink("/proc/self/root", ts.root.join("sysroot")).unwrap();
    let share = ts.share::<&str>(false, &[]);
    // A FIFO is never opened (the resolve would block forever if it were).
    assert_eq!(
        share.resolve(b"pipe").unwrap_err().reason(),
        Some(RejectReason::Forbidden)
    );
    assert_eq!(
        share.resolve(b"pipe/x").unwrap_err().reason(),
        Some(RejectReason::NotADirectory)
    );
    for p in ["fds/0", "fds", "sysroot/etc/passwd"] {
        assert_eq!(
            share.resolve(p.as_bytes()).unwrap_err().reason(),
            Some(RejectReason::ReparsePoint),
            "{p}"
        );
    }
}

#[test]
fn unreadable_items_are_forbidden() {
    use std::os::unix::fs::PermissionsExt;
    let ts = TempShare::new("perm");
    ts.file("locked.txt", b"x");
    ts.file("closed/inner.txt", b"x");
    fs::set_permissions(ts.path("locked.txt"), fs::Permissions::from_mode(0o000)).unwrap();
    fs::set_permissions(ts.path("closed"), fs::Permissions::from_mode(0o000)).unwrap();
    // root bypasses permission bits; the check only means something for a normal user.
    let probe = fs::File::open(ts.path("locked.txt"));
    let share = ts.share::<&str>(false, &[]);
    if probe.is_err() {
        assert_eq!(
            share.resolve(b"locked.txt").unwrap_err().reason(),
            Some(RejectReason::Forbidden)
        );
        assert_eq!(
            share.resolve(b"closed/inner.txt").unwrap_err().reason(),
            Some(RejectReason::Forbidden)
        );
    } else {
        println!("SKIPPED  unreadable_items_are_forbidden: running as root");
    }
    fs::set_permissions(ts.path("closed"), fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn listing_semantics() {
    let ts = TempShare::new("listing");
    ts.file("b.txt", b"bb");
    ts.file("A.txt", b"a");
    ts.file(".hidden.txt", b"h");
    ts.file("desktop.ini", b"[x]");
    ts.file("Thumbs.db", b"t");
    ts.file(".git/config", b"c");
    ts.file("r\u{e9}sum\u{e9}.txt", b"nfc");
    ts.file("re\u{301}sume\u{301}.txt", b"nfd");
    ts.file("sub/inner.txt", b"i");
    ts.file("README.md", b"upper");
    ts.file("readme.md", b"lower");
    symlink(&ts.outside, ts.root.join("link")).unwrap();
    mkfifo(&ts.root.join("pipe"));
    // A name that is not UTF-8 cannot be listed.
    fs::write(ts.root.join(OsStr::from_bytes(b"\xffx.txt")), b"?").unwrap();

    let share = ts.share(false, &[".git/**"]);
    let root = share.resolve(b"").unwrap();
    let listing = share.list(&root, &ListQuery::default(), 1000).unwrap();
    let names: Vec<&str> = listing
        .page
        .entries
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "sub",
            "A.txt",
            "b.txt",
            "link",
            "README.md",
            "readme.md",
            "re\u{301}sume\u{301}.txt",
            "r\u{e9}sum\u{e9}.txt"
        ]
    );
    assert_eq!(listing.unlistable, 1);
    assert!(!listing.truncated);
    let link = listing
        .page
        .entries
        .iter()
        .find(|e| e.name == "link")
        .unwrap();
    assert_eq!(link.attrs.flags(), [EntryFlag::Link]);
    let b = listing
        .page
        .entries
        .iter()
        .find(|e| e.name == "b.txt")
        .unwrap();
    assert_eq!(b.size, 2);
    assert!(b.mtime > gander_core::protocol::Timestamp::UNIX_EPOCH);

    // Case-sensitive duplicates resolve to their own files.
    let mut s = String::new();
    share
        .resolve(b"readme.md")
        .unwrap()
        .into_file()
        .read_to_string(&mut s)
        .unwrap();
    assert_eq!(s, "lower");

    // hidden_patterns hide AND block, case-insensitively.
    for p in [".git/config", ".GIT/config", ".git"] {
        assert_eq!(
            share.resolve(p.as_bytes()).unwrap_err().reason(),
            Some(RejectReason::NotFound),
            "{p}"
        );
    }
    // Dot-files are omitted from listings but still resolvable directly.
    assert_eq!(share.resolve(b".hidden.txt").unwrap().name(), ".hidden.txt");

    // show_hidden lists dot-files, never the always-omitted names, FIFOs or bad names.
    let shown = ts.share::<&str>(true, &[]);
    let root = shown.resolve(b"/").unwrap();
    let all = shown.enumerate(&root).unwrap();
    let names: Vec<&str> = all.entries.iter().map(|e| e.name.as_str()).collect();
    for n in [".hidden.txt", ".git"] {
        assert!(names.contains(&n), "{n} missing");
    }
    for n in ["desktop.ini", "Thumbs.db", "pipe"] {
        assert!(!names.contains(&n), "{n} listed");
    }
    let h = all
        .entries
        .iter()
        .find(|e| e.name == ".hidden.txt")
        .unwrap();
    assert!(h.attrs.hidden);

    // Sub-directory listing, paging, and a file is not listable.
    let sub = share.resolve(b"sub").unwrap();
    let page = share
        .list(
            &sub,
            &ListQuery {
                limit: Some(1),
                ..Default::default()
            },
            1000,
        )
        .unwrap();
    assert_eq!(page.page.entries[0].name, "inner.txt");
    assert!(page.page.next_cursor.is_none());
    let file = share.resolve(b"b.txt").unwrap();
    assert!(matches!(
        share.list(&file, &ListQuery::default(), 1000),
        Err(super::ListError::NotADirectory)
    ));
    let stat = file.stat().unwrap();
    assert_eq!((stat.name.as_str(), stat.size), ("b.txt", 2));

    // Listing the same Resolved twice gives the same answer (each listing has its own handle).
    let again = share.list(&root_of(&share), &ListQuery::default(), 1000);
    assert_eq!(again.unwrap().page.entries.len(), 8);
}

fn root_of(share: &ShareRoot) -> super::Resolved {
    share.resolve(b"").unwrap()
}

#[test]
fn proptest_resolver_never_escapes_or_panics() {
    let ts = TempShare::new("fuzz");
    ts.file("dir/sub/a.txt", b"a");
    ts.file("Program Files Test/x.txt", b"x");
    ts.file("notes~1.txt", b"n");
    symlink(&ts.outside, ts.root.join("junc")).unwrap();
    symlink(
        ts.root.join("dir").join("sub"),
        ts.root.join("dir").join("jin"),
    )
    .unwrap();
    symlink("/proc/self/root", ts.root.join("proc")).unwrap();
    mkfifo(&ts.root.join("fifo"));
    let share = ts.share(false, &["**/hidden"]);

    let vocab = prop_oneof![
        Just("dir".to_owned()),
        Just("DIR".to_owned()),
        Just("sub".to_owned()),
        Just("a.txt".to_owned()),
        Just("junc".to_owned()),
        Just("jin".to_owned()),
        Just("proc".to_owned()),
        Just("fifo".to_owned()),
        Just("secret.txt".to_owned()),
        Just("..".to_owned()),
        Just(".".to_owned()),
        Just("PROGRA~1".to_owned()),
        Just("notes~1.txt".to_owned()),
        Just("a.txt.".to_owned()),
        Just("con".to_owned()),
        Just("hidden".to_owned()),
        Just(String::new()),
        "[a-zA-Z0-9.~ :$]{1,8}",
    ];
    let segments = proptest::collection::vec(vocab, 0..7).prop_map(|s| s.join("/").into_bytes());
    let bytes = proptest::collection::vec(any::<u8>(), 0..64);
    let strategy = prop_oneof![segments, bytes];

    let mut runner = TestRunner::new(Config {
        cases: 512,
        failure_persistence: None,
        ..Config::default()
    });
    runner
        .run(&strategy, |input| {
            match share.resolve(&input) {
                Ok(r) => {
                    // Anything returned is inside the root (independent re-check).
                    prop_assert!(share.verify_within_root(r.handle()).is_ok());
                }
                Err(ResolveError::Rejected(reason)) => {
                    prop_assert_ne!(reason, RejectReason::Escaped, "step 7 fired");
                }
                Err(ResolveError::Io(e)) => prop_assert!(false, "unexpected I/O error {e}"),
            }
            Ok(())
        })
        .unwrap();
}
