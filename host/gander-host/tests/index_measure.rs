// SPDX-License-Identifier: Apache-2.0
//! S1 measurement (not a gate): builds the name index over a real folder READ-ONLY and compares
//! index searches with a full walk. Writes only to a temporary data directory.
//!
//! ```text
//! GANDER_MEASURE_ROOT=/some/large/folder cargo test --release -p gander-host \
//!     --test index_measure -- --ignored --nocapture
//! ```
//!
//! Optional: `GANDER_MEASURE_QUERIES` (comma list), `GANDER_MEASURE_PRIORITY=normal` (does not
//! change anything: the crawler always lowers its own priority; the variable is only echoed).
#![cfg(any(windows, target_os = "linux"))]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gander_core::config::{HostConfig, ShareConfig};
use gander_core::protocol::ShareId;
use gander_core::protocol::files::{EntryKind, StreamDecision};
use gander_core::search::{NameQuery, SearchFilters, SearchSort, fold};
use gander_host::index::{IndexConfig, IndexQuery, IndexService, IndexState};
use gander_win::path::ShareRoot;

fn dir_size(p: &std::path::Path) -> u64 {
    std::fs::read_dir(p)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

/// The walk the API falls back to, without its 2 s bound: every match below the root.
fn walk(root: &ShareRoot, q: &NameQuery) -> (usize, Duration, Option<Duration>) {
    let started = Instant::now();
    let mut first_100 = None;
    let mut hits = 0usize;
    let mut queue = VecDeque::from([String::new()]);
    while let Some(dir) = queue.pop_front() {
        let Ok(r) = root.resolve(dir.as_bytes()) else {
            continue;
        };
        let Ok(all) = root.enumerate(&r) else {
            continue;
        };
        for e in all.entries {
            let p = if dir.is_empty() {
                e.name.clone()
            } else {
                format!("{dir}/{}", e.name)
            };
            if q.matches(&fold(&e.name)) {
                hits += 1;
                if hits == 100 {
                    first_100 = Some(started.elapsed());
                }
            }
            if e.kind == EntryKind::Dir && !e.attrs.link {
                queue.push_back(p);
            }
        }
    }
    (hits, started.elapsed(), first_100)
}

#[test]
#[ignore = "measurement: needs GANDER_MEASURE_ROOT"]
fn measure() {
    let Some(root) = std::env::var_os("GANDER_MEASURE_ROOT").map(PathBuf::from) else {
        eprintln!("GANDER_MEASURE_ROOT is not set");
        return;
    };
    let data = std::env::temp_dir().join(format!("gander-s1-measure-{}", ulid::Ulid::new()));
    let share = ShareConfig {
        id: ShareId::from("shr_measure"),
        name: "measure".into(),
        root: root.clone(),
        show_hidden: false,
        show_path: false,
        hidden_patterns: vec![],
        index_skip: None,
        stream_default: StreamDecision::Ask,
        grants: vec![],
    };
    let host = HostConfig {
        shares: vec![share.clone()],
        ..Default::default()
    };
    let started = Instant::now();
    let svc = IndexService::start(data.join("index"), IndexConfig::default(), &host).unwrap();
    let id = share.id.clone();
    let mut last = Instant::now();
    let built = loop {
        match svc.state(&id) {
            IndexState::Ready { count, truncated } => break (count, truncated),
            IndexState::Off { reason } => panic!("index off: {reason}"),
            IndexState::Building { count } => {
                if last.elapsed() > Duration::from_secs(10) {
                    println!("  building: {count} entries after {:?}", started.elapsed());
                    last = Instant::now();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let crawl = started.elapsed();
    let size = dir_size(&data.join("index"));
    println!(
        "CRAWL root={} entries={} truncated={} time={:.1}s index_bytes={} ({:.1} MiB, {:.0} B/entry)",
        root.display(),
        built.0,
        built.1,
        crawl.as_secs_f64(),
        size,
        size as f64 / (1 << 20) as f64,
        size as f64 / built.0.max(1) as f64
    );

    // Refresh pass with nothing changed (the 30-minute job): restart the service, which runs one
    // at start.
    svc.shutdown();
    let t = Instant::now();
    let svc = IndexService::start(data.join("index"), IndexConfig::default(), &host).unwrap();
    while !svc.state(&id).is_ready() {
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("REOPEN ready_after={:?}", t.elapsed());

    let idx = svc.share(&id).unwrap();
    let queries = std::env::var("GANDER_MEASURE_QUERIES")
        .unwrap_or_else(|_| "readme,invoice,main.rs,gander,a,2026 report,zzzqqqnotthere".into());
    let root_handle = ShareRoot::from_config(&share).unwrap();
    for q in queries.split(',') {
        let nq = NameQuery::new(q).unwrap();
        let filters = SearchFilters::default();
        let mut times = Vec::new();
        let mut matched = 0;
        for _ in 0..5 {
            let t = Instant::now();
            let r = idx
                .search(&IndexQuery {
                    folder: "",
                    query: &nq,
                    filters: &filters,
                    sort: SearchSort::Relevance,
                    want: 216,
                    deadline: Instant::now() + Duration::from_secs(60),
                })
                .unwrap();
            times.push(t.elapsed());
            matched = r.matched;
        }
        times.sort();
        let (walk_hits, walk_time, first_100) = walk(&root_handle, &nq);
        println!(
            "QUERY {q:?}: index matched={matched} median={:?} min={:?} | walk hits={walk_hits} full={:?} first100={:?}",
            times[2], times[0], walk_time, first_100
        );
    }
    svc.shutdown();
    let _ = std::fs::remove_dir_all(&data);
}
