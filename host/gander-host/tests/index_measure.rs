// SPDX-License-Identifier: Apache-2.0
//! S1 measurement (not a gate): builds the name index over a real folder READ-ONLY and compares
//! index searches with a full walk. Writes only to a temporary data directory.
//!
//! ```text
//! GANDER_MEASURE_ROOT=/some/large/folder cargo test --release -p gander-host \
//!     --test index_measure -- --ignored --nocapture
//! ```
//!
//! Optional: `GANDER_MEASURE_QUERIES` (comma list), `GANDER_MEASURE_PRIORITY=normal` (crawl at
//! normal priority instead of the production `nice` 19 / idle I/O class, to measure throughput).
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

/// The walk the API falls back to: matches below the root within `budget` (the API's is 2 s),
/// and whether it covered the whole tree.
fn walk(
    root: &ShareRoot,
    q: &NameQuery,
    budget: Duration,
) -> (usize, Duration, Option<Duration>, bool) {
    let started = Instant::now();
    let mut first_100 = None;
    let mut hits = 0usize;
    let mut queue = VecDeque::from([String::new()]);
    while let Some(dir) = queue.pop_front() {
        if started.elapsed() > budget {
            return (hits, started.elapsed(), first_100, false);
        }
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
    (hits, started.elapsed(), first_100, true)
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
    let normal = std::env::var("GANDER_MEASURE_PRIORITY").is_ok_and(|v| v == "normal");
    let config = IndexConfig {
        low_priority: !normal,
        ..Default::default()
    };
    println!(
        "PRIORITY {}",
        if normal {
            "normal"
        } else {
            "low (nice 19, idle I/O)"
        }
    );
    let svc = IndexService::start(data.join("index"), config.clone(), &host).unwrap();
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
    let svc = IndexService::start(data.join("index"), config, &host).unwrap();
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
        let (walk_hits, walk_time, first_100, done) =
            walk(&root_handle, &nq, Duration::from_secs(2));
        println!(
            "QUERY {q:?}: index matched={matched} median={:?} min={:?} | walk(2 s budget) hits={walk_hits} time={:?} first100={:?} covered_all={done}",
            times[2], times[0], walk_time, first_100
        );
    }
    // One unbounded walk: how long a whole-tree name search takes without an index.
    let nq = NameQuery::new("readme").unwrap();
    let (hits, time, _, _) = walk(&root_handle, &nq, Duration::from_secs(3600));
    println!("FULLWALK \"readme\": hits={hits} time={time:?}");
    svc.shutdown();
    let _ = std::fs::remove_dir_all(&data);
}
