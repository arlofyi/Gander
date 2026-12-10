# Self-update from GitHub releases, a host search index, and ease of use

Status: owner-approved 2026-12-10. Plan: `docs/plans/2026-12-10-self-update-and-search.md`.
Decision record: ADR-0010 (`docs/decisions/0010-self-update.md`).

## Why

The owner follows Gander from a phone. Today every new build means plugging the phone in and
reinstalling, and reinstalling the host by hand. On Linux, search walks the disk on every query and
matches names only, so it is slow on large shares. A phone that has lost its link shows cached
folders without saying so, then "Can't reach this computer" on a folder it never cached, which
reads as a bug.

Owner decisions (2026-12-10):

1. Updates come from GitHub releases of the public repository. The host and the phone each check
   GitHub themselves (option B: no update traffic between them).
2. A release pipeline is approved: `feat/linux-host` merges into `main`, a release workflow runs
   on version tags, a release signing key lives in GitHub secrets with an offline backup the owner
   keeps.
3. **Notify first.** Nothing is downloaded and installed until the user accepts in the UI.
4. Search and ease-of-use work as listed below.

## Part 1: releases and the signed manifest

### Release assets

A tag `vX.Y.Z` on `main` runs `.github/workflows/release.yml`, which publishes a GitHub release
with these assets:

| Asset | Built by | Notes |
| --- | --- | --- |
| `gander-host-X.Y.Z-linux-x86_64.tar.gz` | `cargo xtask linux-package` (new) on `ubuntu-latest` | top folder `gander-X.Y.Z/` with `gander-host`, `gander-render`, `install.sh`-free: the files `install-linux` copies; no paths of the build machine |
| `Gander-X.Y.Z-x64.msi` | `cargo xtask installer-build` on `windows-latest` | unsigned (code signing is still human-gated) |
| `gander-android-X.Y.Z.apk` | `./gradlew assembleRelease` | signed with the release key (secrets), `versionCode` from the version |
| `gander-manifest.json` | `cargo xtask release-manifest` | below |
| `gander-manifest.json.sig` | `openssl dgst -sha256 -sign` | DER ECDSA P-256 signature over the exact manifest bytes |
| `SHA256SUMS` | the publish job | convenience only; clients use the manifest |

One version number covers the host and the app from the first release on (`0.2.0`): the Cargo
workspace version and the Android `versionName` are the same; `versionCode = major*10000 +
minor*100 + patch`.

### Manifest

`gander-manifest.json`, UTF-8 JSON, no BOM:

```json
{
  "schema": 1,
  "version": "0.2.0",
  "tag": "v0.2.0",
  "published_at": "2026-12-11T09:00:00Z",
  "notes": "Short plain-text summary shown in the update prompt (max 2000 chars).",
  "components": {
    "host-linux-x86_64": { "version": "0.2.0", "asset": "gander-host-0.2.0-linux-x86_64.tar.gz", "size": 9123456, "sha256": "<64 hex>" },
    "host-windows-x64":  { "version": "0.2.0", "asset": "Gander-0.2.0-x64.msi", "size": 8034567, "sha256": "<64 hex>" },
    "android":           { "version": "0.2.0", "version_code": 200, "asset": "gander-android-0.2.0.apk", "size": 21000000, "sha256": "<64 hex>", "signer_sha256": "<64 hex: SHA-256 of the APK signing certificate>" }
  }
}
```

Rules for every client:

- **Signature first.** Fetch `gander-manifest.json.sig`, verify it over the raw manifest bytes with
  ECDSA P-256 / SHA-256 (DER) against a public key compiled into the client, before parsing the
  JSON. Several keys may be compiled in (rotation); a signature by any one is accepted.
  Host: `ring::signature::ECDSA_P256_SHA256_ASN1`. Android: `Signature.getInstance("SHA256withECDSA")`.
- The public key lives in one tracked file, `release/update-key.pub.pem` (SPKI PEM), and is
  compiled in from there (`include_str!` on the host, a generated `BuildConfig` field or raw
  resource on Android). Test builds can add a test key only under the `test-hooks` feature or the
  debug build type.
- `schema` must be 1; unknown fields are ignored; a missing component means "no update for me".
- **Only newer.** Offer an update only when the component version is greater than the running
  version (semver, pre-releases never offered). The highest version ever verified is stored and a
  manifest older than it is ignored (no rollback by replaying an old signed manifest).
- **Download, then check.** The asset is downloaded to a private temporary file; its size and
  SHA-256 must equal the manifest's before anything else happens. A mismatch deletes the file and
  reports an error.
- Only `https://api.github.com/repos/arlofyi/Gander/releases/latest` and the asset download URLs
  it returns (`github.com` redirecting to `*.githubusercontent.com`) are fetched. The repository
  is a build constant, not a config value. `User-Agent: Gander-Updater/<version>`, no cookies, no
  device identifiers, nothing else sent.

### Consent and cadence

- Update checks are **off until the user agrees**. The host asks once in its settings window
  (a banner on the Home page: "Check GitHub for Gander updates once a day? Nothing is installed
  without asking." with Turn on / Not now); the Android app asks once on its settings screen and
  in a one-time card on the shares screen. The choice is stored and changeable in settings.
- When on: check at start (after 2 minutes) and every 24 h, plus a "Check now" button.
- A found update shows a notification (host: desktop notification plus a Home banner and an
  "Update available" tray item; Android: a notification in a new `updates` channel plus a banner
  in settings) with the version and notes. **Install** starts the download; **Later** hides it
  until the next version.
- No network failure is shown as an error to the user unless they pressed "Check now".

### Host install step

- **Linux.** Self-update only when the host runs from the per-user install (`install-linux`
  writes `~/.local/lib/gander/install.json` with `{"kind":"linux-user","version":...}`; the
  running exe must be in that folder). Steps: verify; unpack the tarball into
  `~/.local/lib/gander/.staging-<version>/`, refusing any entry that is not a plain file in the
  top folder; check the new `gander-host --version`; rename the current binaries to `*.old`,
  move the new ones in (same filesystem, renames only); spawn the new host detached with the
  same arguments; exit. The new host removes `*.old` after it has started listening. If the new
  host fails to start within 30 s the old files are restored (a small `--post-update-check`
  watchdog the old host spawns before exiting).
- **Windows.** Download and verify the MSI, then on Install run
  `msiexec /i <msi> /passive /norestart` and exit; the MSI's own major upgrade replaces the files
  and the logon task starts the host again (the MSI already relaunches it at the end). Human-gated:
  needs a Windows test run.
- Dev builds (`cargo run`, any exe outside an install) show "Updates are managed by your build"
  and never install.
- An active Stream session or file transfer defers the restart: Install waits until they end
  (the banner says so).

### Android install step

- New permission `REQUEST_INSTALL_PACKAGES`. On Install: download the APK with the app's
  plain (non-pinned) client into `cacheDir/updates/`, verify size and SHA-256, verify that the
  APK's signing certificate SHA-256 equals both `signer_sha256` and the running app's own
  certificate (`PackageManager.getPackageArchiveInfo` with signing certificates), then hand it to
  `PackageInstaller` (session install). If the user has not allowed Gander to install apps, open
  `Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES` for the package first.
- Background check: WorkManager periodic work, 24 h, network-connected constraint.
- The release build gets a `signingConfig` read from environment variables
  (`GANDER_KEYSTORE`, `GANDER_KEYSTORE_PASSWORD`, `GANDER_KEY_ALIAS`, `GANDER_KEY_PASSWORD`);
  without them `assembleRelease` stays unsigned as today. The debug build never self-installs
  (it shows the notice only).

### One-time phone migration

The installed app is a debug build signed with a development key. Android refuses an update
signed by a different key, so the owner uninstalls it once, installs the first release APK
(by cable or download), and pairs again. From then on updates install over it.

## Part 2: host search index

### Index

A per-share name index kept by the host (all platforms; on Windows the Windows Search path stays
first where it applies).

- Store: `redb` file `<data_dir>/index/<share_id>.redb`. Keys are share-relative protocol paths;
  values hold `name`, `kind`, `size`, `mtime`, the parent's key, and the lowercase, NFKD-folded,
  diacritic-stripped name used for matching.
- Build: a background crawler per share, one thread, lowest priority (`nice` 19 and
  `ioprio` idle on Linux where allowed, background mode on Windows), walking through the path
  resolver's rules: hidden and system entries follow the share's `show_hidden`, the always-omitted
  names are skipped, symlinks and junctions are never followed, nothing outside the root.
  Directories named in a default skip list (`node_modules`, `.git`, `target`, `__pycache__`,
  `.cache`, `build/intermediates`) are indexed as folders but not descended; the list is a share
  option (`index_skip`, owner-editable in Settings).
- Caps: 2,000,000 entries per share (then `truncated`), crawl paused while a Stream session runs.
- Refresh: every 30 minutes a refresh walk `stat`s each indexed directory and re-reads only those
  whose mtime changed (directory mtime changes on add, remove and rename of children). Changes the
  existing watcher sees for open folders are applied at once.
- The index is a cache: deleting the folder only costs a rebuild. It never stores file contents.
- Status per share (`building` with a count, `ready`, `off`) is shown in the host Shares page and
  advertised in `/v1/shares` as `search: "indexed"` once ready (the existing enum value).

### Query

`GET /v1/shares/{share}/search` keeps its parameters and gains optional filters (OpenAPI and
test vectors updated; unknown values are 400 `bad_request`):

| Parameter | Values | Meaning |
| --- | --- | --- |
| `kind` | `file`, `dir` | only files or only folders |
| `type` | comma list of `image`, `video`, `audio`, `document`, `pdf`, `spreadsheet`, `presentation`, `text`, `code`, `archive` | extension groups (one table in `gander-core`, shared with the client via test vectors) |
| `modified_after`, `modified_before` | RFC 3339 | mtime range |
| `sort` | `relevance` (default), `modified`, `name`, `size` | order |

Matching: the query is split into words; every word must occur in the folded name (AND). Relevance
order: exact name, name starts with the query, every word at a word start, substring; ties broken
by newer mtime. `via` in the response gains `"index"` beside `"walk"` and `"windows_search"`.

Every hit goes through the same steps as `api/indexed.rs` (resolve through `ShareRoot::resolve`,
listing filter on each ancestor, entry taken from the handle), so a stale index row can never
name a file the listing would not show. The bounded walk stays as the fallback while the index is
building, and honours the same filters.

Content search on Linux (`scope=content`): when the folder is inside GNOME localsearch's indexed
folders, ask it (`localsearch search --disable-color -l <limit> <words>` through the session bus,
run as the user), map the returned `file://` URIs exactly like Windows Search rows, and answer
`via: "localsearch"`; otherwise answer the name search and set `content_unavailable: true`.
The host never changes localsearch's configuration by itself; the Shares page offers "Let
GNOME index this folder for content search" which runs `localsearch index --add <root>` on click.

## Part 3: phone ease of use

1. **Offline is visible.** When a folder comes from the saved snapshot, the browser shows a
   banner: "Offline: showing the copy from <relative time>. Retry". A folder never saved shows
   "This folder hasn't been opened before, so there is no saved copy. Gander can't reach
   <host> right now." with Retry and a "Connection help" link to the diagnostics screen.
2. **Search everywhere.** A search field on the shares screen searches every share of every
   paired host in parallel (each share's search endpoint), results grouped by share, streamed in
   as they arrive. Inside a folder the search stays scoped to that folder with a chip "Search all
   shares".
3. **Filters.** Chips: Type (the groups above), Modified (today, 7 days, 30 days, this year, any),
   Folders only / Files only, and Sort. Sent as the new parameters; for hosts that reject them
   (older hosts answer 400) the app filters client-side by extension and date.
4. **Recent searches.** The last 10 queries per host, stored locally, shown when the field is
   empty, each removable, plus "Clear".
5. **Faster folders.** Prefetch the next page when the list is 70 % scrolled; show the cached
   listing at once and refresh it in place (stale-while-revalidate with the existing etag).
6. **Updates screen.** Settings > About & updates: version, the consent switch, Check now, the
   available update with notes and Install.

## Security notes

- New outbound traffic: only to GitHub, only after consent, only the release metadata and assets.
  `docs/security.md` gets a section; the "no telemetry" rule holds (no identifiers sent).
- A stolen release signing key lets an attacker offer a build, which the user must still accept;
  the APK signing key is separate and Android enforces it. Both keys are kept out of the repo
  (GitHub secrets plus an offline backup).
- Installing never runs anything but the verified host binaries or the verified MSI/APK.
- The index holds names, sizes and dates of shared folders only; it is in the per-user data
  directory, which already holds the device tokens.

## Not in scope

Delta updates, update channels (beta), store distribution, a phone-side index, content search on
Windows outside Windows Search, iOS.
