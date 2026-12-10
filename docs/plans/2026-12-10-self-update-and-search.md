# Plan: self-update, host search index, phone ease of use

Spec: `docs/specs/2026-12-10-self-update-and-search.md`. ADR: `docs/decisions/0010-self-update.md`.
Integration branch: `feat/self-update-search` (from `feat/linux-host`), worktree
`.worktrees/su-integrate`. Each work package runs on its own branch and worktree off it and is
merged by the conductor in the order below.

## Defaults for open decisions

- Version of the first release: `0.2.0` for host and app.
- HTTPS client on the host: `ureq` 3 with rustls (ring) and `webpki-roots`; if `cargo deny`
  refuses it, hyper-util's client with the workspace rustls.
- Android verification: platform `SHA256withECDSA` and `MessageDigest`; WorkManager for the
  daily check (new dependency, licence Apache-2.0).
- Extension groups: one table in `gander-core::filetypes`, exported as a test vector file
  `protocol/test-vectors/filetypes.json` that the Android unit tests read.
- Index skip list default: `node_modules`, `.git`, `target`, `__pycache__`, `.cache`, `.gradle`,
  `.venv`, `venv`, `.next`, `dist`, `build`.
- Anything the spec leaves open: pick the simpler option and record it in the package report.

## Work packages

| WP | Branch | Scope | Gate (must pass in its worktree) |
| --- | --- | --- | --- |
| U1 host update | `wp/u1-host-update` | `gander-core::update` (manifest types, semver compare, ECDSA verify with `ring`, size/hash check) with tests using a test key; `gander-host` updater service (consent setting in config, daily check, GitHub fetch, download, Linux install + restart + watchdog, Windows MSI launch), Home banner, tray item, notification, Settings "Updates" section; `install-linux` writes `install.json`; `cargo xtask linux-package` and `cargo xtask release-manifest`; `.github/workflows/release.yml`; version 0.2.0 | `cargo fmt --check`, `cargo lint`, `cargo test --workspace`, `wincheck.sh --workspace --all-targets` (both check and clippy), an end-to-end test that serves a signed manifest and tarball from a local test server (test-hooks base URL override) and installs into a temporary prefix |
| U2 Android update | `wp/u2-android-update` | release `signingConfig` from env, `versionCode` scheme, `UpdateChecker` (GitHub fetch, verify, store highest version), WorkManager job, notification channel, About & updates screen, consent card, download + certificate check + PackageInstaller | `./gradlew --no-daemon assembleDebug testDebugUnitTest lintDebug assembleRelease` (unsigned ok), unit tests for verify, version compare, rollback refusal using the shared test vectors |
| S1 host index | `wp/s1-host-index` | `gander-host` index module (redb, crawler, refresh, watcher hook, status), search filters and sort in core and API, `via: "index"`, localsearch content search, Shares page status and skip list, OpenAPI + test vectors + e2e-host cases | fmt, lint, tests, wincheck, `cargo xtask e2e-host`, `cargo xtask vectors-check` |
| S2 Android UX | `wp/s2-android-ux` | offline banners, all-shares search, filter chips, recent searches, prefetch, stale-while-revalidate, DTOs for the new parameters and `via` values | Android gate as U2; `ProtocolDtoTest` with the updated vectors |

Merge order: S1, U1, S2, U2 (protocol first, then the clients). After each merge run
`cargo xtask test-all --skip-android` and the Android gate.

## Human-gated

- Adding the GitHub secrets (`GANDER_UPDATE_SIGNING_KEY`, `GANDER_KEYSTORE_B64`,
  `GANDER_KEYSTORE_PASSWORD`, `GANDER_KEY_ALIAS`, `GANDER_KEY_PASSWORD`): needs a token with
  admin rights on the repository.
- Pushing `main` and the tag `v0.2.0` (approved 2026-12-10).
- Uninstalling the debug app on the phone and installing the first release APK.
- A Windows run of the MSI update path.
- Backing up `~/.local/share/gander-release/` (both private keys) somewhere offline.

## Report

`docs/reports/2026-12-10-self-update-and-search-report.md`: what was built per WP, gate output,
what was deferred and why, the owner's steps.
