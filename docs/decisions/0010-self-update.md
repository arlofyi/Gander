# 0010. Self-update from signed GitHub releases

- Status: Accepted (owner, 2026-12-10)
- Date: 2026-12-10

## Context

Every new build means reinstalling the host by hand and plugging the phone in. The security model
says "no auto-update without consent" and "no telemetry"; the master plan (WP-83) already planned
an opt-in update check against GitHub releases. The Android app supports API 26, which has no
platform Ed25519.

## Options

1. Host and phone each check GitHub releases (chosen by the owner).
2. The host checks GitHub and serves the APK to paired phones over the private network.
3. The host pulls the repository and rebuilds itself.

## Decision

Option 1. A tag builds every artifact in CI and publishes a manifest signed with an ECDSA P-256
key (verifiable with `ring` and with the platform `SHA256withECDSA` on API 26). Checks are off
until the user agrees; a found update is only installed after the user accepts it. Details in
`docs/specs/2026-12-10-self-update-and-search.md`.

## Consequences

- The host and the app make outbound HTTPS requests to GitHub when the user has turned checks on.
  `docs/security.md` records it.
- Two private keys exist outside the repository (manifest key, APK key); losing the APK key means
  every phone reinstalls. The owner keeps an offline backup.
- The installed debug app has to be replaced once by the release-signed app.
- Releases need `feat/linux-host` on `main` and a working release workflow.
