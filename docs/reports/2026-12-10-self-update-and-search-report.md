# Report: self-update, search index, phone ease of use (2026-12-10)

Spec `docs/specs/2026-12-10-self-update-and-search.md`, plan
`docs/plans/2026-12-10-self-update-and-search.md`, ADR-0010. Branch `feat/self-update-search`
(from `feat/linux-host`), four work packages merged in the order U2, S2, U1, S1.

## Built

- **U1 host update:** `gander_core::update` (manifest schema 1, ECDSA P-256 verify with `ring`
  before parsing, semver, anti-rollback, streaming size/SHA-256 check), `gander_host::update`
  (consent in `[updates] check`, 2 min + 24 h checks, GitHub-only HTTPS allowlist, Linux staged
  install with `--post-update-check` watchdog and rollback, Windows `msiexec`, restart deferred
  during Stream or transfers), banner, Settings section, tray item, notification;
  `xtask linux-package`, `xtask release-manifest`, `install-linux` writes `install.json`;
  `.github/workflows/release.yml`; version 0.2.0; `docs/security.md` "Updates".
- **U2 Android update:** version from `gander.version`, versionCode 200, release signing from
  env, `UpdateChecker`, WorkManager daily job, `updates` channel, About & updates screen, consent
  card, APK download with size/hash/certificate checks and `PackageInstaller`.
- **S1 host index:** per-share redb name index (`<data>/index/`), low-priority crawler, skip list
  (`index_skip`), 30 min mtime refresh, watcher updates, filters `kind`, `type`,
  `modified_after`, `modified_before`, `sort` on every search path, LocalSearch content search,
  Shares page status. Measured on 409k entries: 73-121 ms searches, 128 MiB index
  (`docs/specs/2026-12-10-search-index-findings.md`).
- **S2 phone:** offline and never-saved banners with Retry, search across all shares, filter
  chips with fallback for older hosts, recent searches, prefetch at 70 %.

## Deviations from the spec

- `via`: Windows Search already answered `"index"`, so `"index"` covers both it and the new name
  index; `"localsearch"` is new. `content_unavailable` is sent only when true.
- Search cursors carry the filters (`n1.`, `l1.` prefixes); reusing one with other filters is 400.
- Trust roots on the host come from the OS store (`rustls-native-certs`); `webpki-roots` pulls a
  licence `deny.toml` refuses.
- The consent banner shows above every host page except Settings (there is no Home page).
- `cargo deny` advisories already failing on the base were fixed by lock-file bumps.

## Gate on the merged branch

fmt, clippy `-D warnings`, `cargo deny`, both Windows type-checks, vectors-check, docs-check and
`e2e-host` passed. `cargo test --workspace` passed except one `gander-render` tile test under
heavy load (render worker timeout); it passes alone on a quiet machine (6/6). Android
`assembleDebug testDebugUnitTest lintDebug assembleRelease` passed (1017 tests). The release APK
is signed with the release key and passes the 16 KB check.

## Not done

- No real GitHub fetch yet (no release exists); `release.yml` not run.
- Windows MSI update path, Windows build of the index (type-checked only).
- The Android install path on a device; instrumented tests for the new screens.
- Index compaction after the first crawl; `install-linux` from a release tarball.
