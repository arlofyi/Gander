# Protocol test vectors

Machine-readable fixtures shared by every host implementation (Rust first; macOS and Linux later)
and, where relevant, by client test suites. Add new vector files here rather than hard-coding
cases in one language's tests.

## `paths.json`

Hostile and benign protocol paths for the resolver specified in
`docs/specs/2026-11-01-path-resolution.md`.

Template tokens inside `input` and fixture values:

| Token | Meaning |
| --- | --- |
| `{{segment:'a'*100}}` | the character repeated N times |
| `{{repeat:'d/',129}}` | the string repeated N times |
| `{{bytes:0xC3,0x28}}` | raw bytes (used for invalid UTF-8; the test harness must pass bytes, not a Rust `str`) |
| `{{outside}}` | a temp directory created outside the share root |
| `{{root}}` | the share root |
| `{{same}}` | the same value as `input` |

Fixture keys: `files` (created with small content), `dirs`, `symlinks` (`dir: true` for directory
links), `junctions` (Windows; a POSIX runner creates a directory symlink instead), `fifos` (POSIX named pipes), `reparse` (creates a file carrying the named reparse tag where the
harness can; otherwise the vector is skipped), `attrs` (Windows attributes per name), `share`
(share-level options for this vector), `race` (a described mutation the test performs after
`resolve` returns).

Vectors carrying `privilege` are skipped with an explicit message when the fixture cannot be
created in the current environment. Silent skips are a test bug.

## `policy.json`

Stream launch policy vectors for `docs/specs/2026-11-01-stream-launch-policy.md` ("Policy: who
may open what"). Each vector names a file; the test resolves its extension against the fake
association table `associations` (or the vector's own `handler`), applies the app catalogue
`catalogue` (the fields of `apps.toml`) and checks `expect` (`allowed | refused | ask`), the
decision path `reason` and, for browser handlers, `browser` (the isolated-window launch).
Optional per-vector keys: `share_default`, `stream_permitted`, `app` (catalogue id the client
asked for), `handler` (`null` means nothing is registered). The Rust runner is
`host/gander-core/tests/policy_vectors.rs`.

## `sas.json`

Short authentication string vectors for pairing (`docs/specs/2026-11-01-pairing-and-trust.md`,
flow A and B). Each vector gives the host's DER `SubjectPublicKeyInfo` (`host_spki_der_hex`), both
nonces (hex and base64url), the intermediate SHA-256 and `first_20_bits`, and the expected code
(`sas_digits`, display form `sas`). Byte-level choices the spec leaves open are fixed in the file's
`description`: the SPKI enters the hash as DER bytes (not its hash), nonces as raw bytes, and the
20-bit value is reduced modulo 1 000 000 before zero-padding. `sas-mitm-other-spki` uses another
key with the same nonces and must give a different code. The vectors were generated with an
independent implementation (Python `hashlib`); the Rust runner is
`host/gander-core/tests/sas_vectors.rs`, the Android client (WP-22) reads the same file.

## `filetypes.json`

The extension groups of the search `type` parameter (S1,
`docs/specs/2026-12-10-self-update-and-search.md`, Part 2). `groups` is generated from
`host/gander-core/src/filetypes.rs` (the table's unit test fails when the file and the table
differ); `vectors` classify sample names (`group: null` means none, folders never have one). The
Android client filters an older host's answers with the same table.

## `search.json`

Search name matching (S1): `fold` vectors (NFKD, diacritics removed, lower case) and `vectors`
giving a query, a name and the expected relevance (`exact`, `prefix`, `word_starts`,
`substring`, or `null` for no match). Every word of the query must occur in the folded name. The
Rust runner is `host/gander-core/tests/search_vectors.rs`.

## `tiles.json`

Deep-zoom tile pyramid vectors (WP-67, `docs/specs/2026-11-01-preview-renderers.md`, "Deep-zoom
tiles"). Each vector gives the top-level size of a page (`top`, pixels) and the expected number of
`levels` (null when the page cannot be tiled), the size of every level (`level_sizes`), the tile
grid of every level (`grids`, columns and rows) and sample tiles by `level`, `x`, `y`: `expect` is
null when the tile does not exist, else the tile image `size` and the area it shows, `src` (x, y,
width, height in top-level pixels, clipped to the page). The Rust runner is the unit test in
`host/gander-core/src/tiles.rs`; the Android client reads the same file (`TilePyramidTest`,
property `gander.tileVectors`).

## `update.json`

Self-update vectors (`docs/specs/2026-12-10-self-update-and-search.md` Part 1), shared by the
host (`gander_core::update`) and the Android client. `test_public_key_pem` is the TEST key
(`host/gander-core/src/update/test-key.pub.pem`), never trusted by a release build; every
signature was made with `openssl dgst -sha256 -sign`, as the release workflow signs. Each vector
has a `kind`:

| Kind | Fields | Check |
| --- | --- | --- |
| `signature` | `manifest` (the exact signed text), `signature_b64`, `valid` | verify ECDSA P-256 / SHA-256 (DER) with the test key, then parse schema 1; `valid` is whether both pass |
| `version` | `a`, `b`, `cmp` (`<`, `=`, `>`) | semver order; pre-releases sort before their release, build metadata is ignored |
| `offer` | `manifest`, `component`, `running`, `highest_seen` (or `null`), `expect` | `update`, `up_to_date`, `no_component`, `pre_release` or `replayed` (manifest older than `highest_seen`) |
