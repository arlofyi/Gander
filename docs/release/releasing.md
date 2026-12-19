# Releasing Gander

A release is a `vX.Y.Z` tag on `main`. `.github/workflows/release.yml` builds the Linux tarball,
the Windows MSI and the signed Android APK, writes and signs `gander-manifest.json`, and publishes
the GitHub release. Every installed host and app checks that release once a day (after the user
has allowed update checks) and offers the update; nothing installs without the user's go-ahead
(ADR-0010).

## Who can release

Any collaborator. The safeguards are on the repository, not on a person:

- `main` is protected: changes land through a pull request with one approval from someone other
  than its author, and the required CI checks must pass.
- The release workflow refuses a tag whose commit is not on `main`, so only reviewed code ships.
- The signing keys are secrets of the `release` environment, which only `v*` tag runs may use.
  Nobody can read them back, and branch or pull request runs never get them.
- A ruleset stops `v*` tags from being deleted or moved once pushed.

## Steps

1. Bump the version in one pull request: `[workspace.package] version` in `Cargo.toml` and
   `gander.version` in `client/android/gradle.properties` (the same `X.Y.Z`, never a pre-release
   such as `1.0.0-rc1`; clients ignore those). Move the `## Unreleased` notes in `CHANGELOG.md`
   under `## X.Y.Z`.
2. Get it approved and merge it.
3. Tag the merge commit and push the tag:

   ```sh
   git switch main && git pull --ff-only
   git tag -a vX.Y.Z -m "Gander X.Y.Z"
   git push origin vX.Y.Z
   ```

4. Watch the `release` run in the Actions tab. When it is green, the release and its six assets
   are live and clients pick it up at their next daily check (or at once with "Check now").

A failed run publishes nothing. Fix the cause on `main` and release the next patch version; a
pushed tag cannot be moved.

## The keys

| Environment secret | What it is |
| --- | --- |
| `GANDER_UPDATE_SIGNING_KEY` | ECDSA P-256 private key (PEM) that signs the manifest; its public half is `release/update-key.pub.pem`, compiled into every host and app |
| `GANDER_KEYSTORE_B64` | The Android release keystore, base64 |
| `GANDER_KEYSTORE_PASSWORD`, `GANDER_KEY_ALIAS`, `GANDER_KEY_PASSWORD` | Its passwords and key alias |

The originals are kept offline by the owner. Losing the Android keystore means no later APK can
update an installed app (users would have to uninstall and reinstall). Losing the update key means
shipping a new public key in a release signed with the old one. Never commit either key, and never
print them in a workflow.
