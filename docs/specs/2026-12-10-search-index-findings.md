# Search index: measurements (S1)

Spec: `2026-12-10-self-update-and-search.md` (Part 2). Plan: `../plans/2026-12-10-self-update-and-search.md`
(package S1). Code: `host/gander-host/src/index/`, harness `host/gander-host/tests/index_measure.rs`.

## Setup

- Measured 2026-12-10 on the Linux dev laptop (Ubuntu 26.04, kernel 7.0), release build.
- Tree: the owner's work folder on the Samsung SSD, NTFS through `ntfs-3g` (FUSE), shared
  READ-ONLY by a test configuration (default options: `show_hidden` off, no hidden patterns, the
  default skip list). The index went to a temporary data directory that was deleted afterwards;
  the real `~/.config/gander` and the running host were not touched.
- Command:
  `GANDER_MEASURE_PRIORITY=normal GANDER_MEASURE_ROOT=<folder> cargo test --release -p gander-host --test index_measure -- --ignored --nocapture`
- The machine was shared with other builds: load average about 28 when the run started, 5 at its
  end. The page cache was warm for part of the tree (earlier partial runs).

## Results

| What | Value |
| --- | --- |
| Entries indexed | 409,327 (not truncated) |
| Full crawl, normal priority | 94.4 s (about 4,300 entries/s; 88,438 after the first 10 s) |
| Full crawl, production priority (`nice` 19, idle I/O class) under load average 30-35 | about 300 entries/s (28,705 after 100 s; stopped by hand) |
| Index file | 128.5 MiB, about 329 bytes per entry |
| Reopen of a complete index (host restart) | ready after 10 ms (the mtime refresh then runs in the background) |
| Unbounded walk of the same tree for `readme` | 44.4 s, 821 hits |

Searches over the whole share (`folder = ""`, relevance order, best 216 kept; median of 5 runs),
against the bounded walk the host uses without an index (2 s budget, the API's):

| Query | Index matches | Index time (median) | Walk hits in 2 s | Walk covered the tree |
| --- | ---: | ---: | ---: | --- |
| `readme` | 818 | 116 ms | 97 | no |
| `invoice` | 244 | 78 ms | 25 | no |
| `main.rs` | 20 | 93 ms | 0 | no |
| `gander` | 72 | 73 ms | 19 | no |
| `a` | 227,241 | 311 ms | 12,910 | no |
| `2026 report` | 82 | 121 ms | 4 | no |
| `zzzqqqnotthere` | 0 | 97 ms | 0 | no |

The index scans every row of the share in about 75-120 ms on this tree (decode plus a folded
substring test per row); a one-letter query that matches half the rows costs 311 ms because every
match is ranked. The API then resolves only the page it returns (100 rows by default) through the
path resolver. The walk finds about a tenth of the matches within its 2 s budget and needs about
45 s to cover the tree once.

The index matches 818 `readme` names where the unbounded walk finds 821: three are inside folders
on the default skip list (`node_modules`, `build`, ...), which the index lists but does not
descend.

## What this means

- Searching is fast enough to answer from the index on every keystroke the phone debounces
  (well under the 2 s budget, even for a one-letter query on 400 k entries). The 2,000,000-entry cap
  keeps a worst-case scan near 1.5 s on this hardware.
- The first crawl of a large share takes minutes at normal priority; at the production priority
  on a busy machine it is starved (about 300 entries/s), which is the intended trade-off: the
  index never competes with the owner's work, and searches walk until it is ready.
- The index file is about 330 bytes per entry (redb page overhead and the copy-on-write commits
  of the crawl). 2,000,000 entries would be about 650 MiB; compaction after the first crawl
  (`redb::Database::compact`) is a possible follow-up if that matters.
- Not measured separately: the 30-minute refresh pass (one `stat` per indexed folder, no
  enumeration of unchanged folders; bounded above by the 44 s full walk on this tree) and
  LocalSearch content queries (the test folder is not in LocalSearch's indexed folders; the
  code path is covered by unit tests of its parsing and mapping).
