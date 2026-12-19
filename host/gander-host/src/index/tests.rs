// SPDX-License-Identifier: Apache-2.0
//! The index service on real folders (a temporary tree, the real path resolver).

use super::*;
use gander_core::config::HostConfig;
use gander_core::protocol::files::StreamDecision;
use std::sync::atomic::{AtomicBool, Ordering};

struct Tree {
    dir: PathBuf,
}

impl Tree {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("gander-index-{}", ulid::Ulid::new()));
        std::fs::create_dir_all(dir.join("share")).unwrap();
        std::fs::create_dir_all(dir.join("data")).unwrap();
        Self { dir }
    }
    fn root(&self) -> PathBuf {
        self.dir.join("share")
    }
    fn data(&self) -> PathBuf {
        self.dir.join("data")
    }
    fn file(&self, rel: &str) {
        let p = self.root().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, rel.as_bytes()).unwrap();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn share(root: PathBuf) -> ShareConfig {
    ShareConfig {
        id: ShareId::from("shr_t"),
        name: "T".into(),
        root,
        show_hidden: false,
        show_path: false,
        hidden_patterns: vec!["**/secret".into()],
        index_skip: None,
        stream_default: StreamDecision::Ask,
        grants: vec![],
    }
}

fn host(shares: Vec<ShareConfig>) -> HostConfig {
    HostConfig {
        shares,
        ..Default::default()
    }
}

fn fast() -> IndexConfig {
    IndexConfig {
        refresh: Duration::from_secs(3600),
        busy_poll: Duration::from_millis(20),
        retry: Duration::from_millis(50),
        ..Default::default()
    }
}

fn wait(what: &str, mut ok: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !ok() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn ready(svc: &IndexService) -> Arc<ShareIndex> {
    let id = ShareId::from("shr_t");
    wait("ready", || svc.state(&id).is_ready());
    svc.share(&id).unwrap()
}

fn find(
    idx: &ShareIndex,
    folder: &str,
    q: &str,
    filters: &SearchFilters,
    sort: SearchSort,
) -> Vec<String> {
    let query = NameQuery::new(q).unwrap();
    idx.search(&IndexQuery {
        folder,
        query: &query,
        filters,
        sort,
        want: 100,
        deadline: Instant::now() + Duration::from_secs(10),
    })
    .map(|r| r.paths)
    .unwrap_or_else(|| vec!["<none>".into()])
}

fn names(idx: &ShareIndex, q: &str) -> Vec<String> {
    let mut v = find(idx, "", q, &SearchFilters::default(), SearchSort::Name);
    v.sort();
    v
}

#[test]
fn builds_through_the_resolver_rules_and_searches() {
    let t = Tree::new();
    t.file("Docs/Budget 2026.xlsx");
    t.file("Docs/old/budget-2025.pdf");
    t.file("Docs/R\u{e9}sum\u{e9}.pdf");
    t.file(".hidden/budget.txt");
    // Linux hides dot-files; Windows hides by the attribute, so set it there.
    #[cfg(windows)]
    {
        let out = std::process::Command::new("attrib")
            .arg("+h")
            .arg(t.root().join(".hidden"))
            .output()
            .unwrap();
        assert!(out.status.success(), "attrib +h failed");
    }
    t.file("Docs/secret/budget.txt");
    t.file("node_modules/budget/index.js");
    t.file("app/build/intermediates/budget.bin");
    t.file("outside/budget-outside.txt");
    #[cfg(unix)]
    std::os::unix::fs::symlink(t.root().join("outside"), t.root().join("linked")).unwrap();
    let mut s = share(t.root());
    s.index_skip = Some(vec!["node_modules".into(), "build/intermediates".into()]);
    let svc = IndexService::start(t.data().join("index"), fast(), &host(vec![s])).unwrap();
    let idx = ready(&svc);

    // Hidden entries, hidden patterns, skipped folders' children and link targets are absent;
    // skipped folders themselves are names.
    assert_eq!(
        names(&idx, "budget"),
        vec![
            "Docs/Budget 2026.xlsx",
            "Docs/old/budget-2025.pdf",
            "outside/budget-outside.txt",
        ]
    );
    assert_eq!(names(&idx, "node_modules"), vec!["node_modules"]);
    assert_eq!(
        names(&idx, "intermediates"),
        vec!["app/build/intermediates"]
    );
    #[cfg(unix)]
    assert_eq!(names(&idx, "linked"), vec!["linked"]);
    // Folded, AND of words.
    assert_eq!(names(&idx, "resume"), vec!["Docs/R\u{e9}sum\u{e9}.pdf"]);
    assert_eq!(names(&idx, "2026 BUDGET"), vec!["Docs/Budget 2026.xlsx"]);
    // A folder scope sees only what is below it; a skipped folder is not answered.
    assert_eq!(
        find(
            &idx,
            "Docs/old",
            "budget",
            &SearchFilters::default(),
            SearchSort::Relevance
        ),
        vec!["Docs/old/budget-2025.pdf"]
    );
    assert_eq!(
        find(
            &idx,
            "node_modules",
            "budget",
            &SearchFilters::default(),
            SearchSort::Relevance
        ),
        vec!["<none>"]
    );
    // Filters.
    let pdf = SearchFilters {
        types: vec![TypeGroup::Pdf],
        ..Default::default()
    };
    let mut got = find(&idx, "", "budget", &pdf, SearchSort::Name);
    got.sort();
    assert_eq!(got, vec!["Docs/old/budget-2025.pdf"]);
    let dirs = SearchFilters {
        kind: Some(EntryKind::Dir),
        ..Default::default()
    };
    assert_eq!(
        find(&idx, "", "o", &dirs, SearchSort::Name),
        vec!["Docs", "node_modules", "Docs/old", "outside"],
        "sorted by folded name, not path"
    );
    // Relevance: exact, then prefix, then word start, then substring.
    t.file("x/report");
    t.file("x/report.pdf");
    t.file("x/final report.pdf");
    t.file("x/myreport.pdf");
    svc.dir_changed(&ShareId::from("shr_t"), "");
    wait("re-read", || names(&idx, "report").len() == 4);
    assert_eq!(
        find(
            &idx,
            "",
            "report",
            &SearchFilters::default(),
            SearchSort::Relevance
        ),
        vec![
            "x/report",
            "x/report.pdf",
            "x/final report.pdf",
            "x/myreport.pdf"
        ]
    );
    svc.shutdown();
    assert!(t.data().join("index").join("shr_t.redb").is_file());
}

#[test]
fn rereads_follow_changes_and_the_index_survives_a_restart() {
    let t = Tree::new();
    t.file("a/one.txt");
    t.file("a/sub/two.txt");
    let config = host(vec![share(t.root())]);
    let id = ShareId::from("shr_t");
    {
        let svc = IndexService::start(t.data().join("index"), fast(), &config).unwrap();
        let idx = ready(&svc);
        assert_eq!(names(&idx, "two"), vec!["a/sub/two.txt"]);

        // A new file and a new folder with content, reported by the watcher.
        t.file("a/three.txt");
        t.file("a/new/deep/four.txt");
        svc.dir_changed(&id, "a");
        wait("new entries", || {
            names(&idx, "four") == vec!["a/new/deep/four.txt"]
        });
        assert_eq!(names(&idx, "three"), vec!["a/three.txt"]);

        // A removed folder takes everything below it.
        std::fs::remove_dir_all(t.root().join("a/sub")).unwrap();
        svc.dir_changed(&id, "a");
        wait("removal", || names(&idx, "two") == Vec::<String>::new());
        assert!(names(&idx, "sub").is_empty());
        svc.shutdown();
    }
    // Restart: ready at once from the file, and the start-up refresh sees what changed while the
    // host was not running.
    t.file("a/new/five.txt");
    let svc = IndexService::start(t.data().join("index"), fast(), &config).unwrap();
    let idx = ready(&svc);
    wait("refresh at start", || {
        names(&idx, "five") == vec!["a/new/five.txt"]
    });
    assert_eq!(names(&idx, "four"), vec!["a/new/deep/four.txt"]);
    svc.shutdown();
}

#[test]
fn the_periodic_refresh_rereads_changed_folders() {
    let t = Tree::new();
    t.file("a/one.txt");
    let config = IndexConfig {
        refresh: Duration::from_millis(100),
        ..fast()
    };
    let svc =
        IndexService::start(t.data().join("index"), config, &host(vec![share(t.root())])).unwrap();
    let idx = ready(&svc);
    t.file("a/later.txt");
    wait("refresh", || names(&idx, "later") == vec!["a/later.txt"]);
    svc.shutdown();
}

#[test]
fn the_cap_truncates_and_option_changes_rebuild() {
    let t = Tree::new();
    for i in 0..10 {
        t.file(&format!("f{i}.txt"));
    }
    t.file(".dot.txt");
    let config = IndexConfig {
        max_entries: 4,
        ..fast()
    };
    let mut s = share(t.root());
    let svc = IndexService::start(t.data().join("index"), config, &host(vec![s.clone()])).unwrap();
    let id = ShareId::from("shr_t");
    wait("ready", || svc.state(&id).is_ready());
    assert_eq!(
        svc.state(&id),
        IndexState::Ready {
            count: 4,
            truncated: true
        }
    );
    // show_hidden changes the binding: the index is rebuilt and the dot-file appears.
    s.show_hidden = true;
    let idx_before = svc.share(&id).unwrap();
    svc.sync(&host(vec![s.clone()]));
    let idx = svc.share(&id).unwrap();
    assert!(!Arc::ptr_eq(&idx_before, &idx));
    assert!(
        svc.ready_for(&share(t.root())).is_none(),
        "built for other options"
    );
    wait("rebuilt", || idx.state().is_ready());
    // Removing the share deletes its file.
    svc.sync(&host(vec![]));
    wait("file removed", || {
        !t.data().join("index/shr_t.redb").exists()
    });
    svc.shutdown();
}

#[test]
fn the_crawl_waits_while_busy_and_a_missing_folder_is_off() {
    let t = Tree::new();
    t.file("a.txt");
    let busy = Arc::new(AtomicBool::new(true));
    let svc = IndexService::start(t.data().join("index"), fast(), &host(vec![])).unwrap();
    {
        let busy = Arc::clone(&busy);
        svc.set_busy(Arc::new(move || busy.load(Ordering::SeqCst)));
    }
    svc.sync(&host(vec![share(t.root())]));
    let id = ShareId::from("shr_t");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(svc.state(&id), IndexState::Building { count: 0 });
    busy.store(false, Ordering::SeqCst);
    wait("ready", || svc.state(&id).is_ready());

    let mut gone = share(t.dir.join("missing"));
    gone.id = ShareId::from("shr_gone");
    svc.sync(&host(vec![gone]));
    let gid = ShareId::from("shr_gone");
    wait("off", || matches!(svc.state(&gid), IndexState::Off { .. }));
    svc.shutdown();
}

#[test]
fn skip_list_matching() {
    let skip: Vec<String> = vec!["node_modules".into(), "build/intermediates".into()];
    assert!(is_skipped(&skip, "a/node_modules", "node_modules"));
    assert!(!is_skipped(&skip, "a/node_modules2", "node_modules2"));
    assert!(is_skipped(
        &skip,
        "app/build/intermediates",
        "intermediates"
    ));
    assert!(is_skipped(&skip, "build/intermediates", "intermediates"));
    assert!(!is_skipped(
        &skip,
        "app/xbuild/intermediates",
        "intermediates"
    ));
    assert!(!is_skipped(&skip, "intermediates", "intermediates"));
    assert_eq!(file_name(&ShareId::from("shr_01AB")), "shr_01AB.redb");
    assert!(file_name(&ShareId::from("../x")).starts_with("x-"));
}
