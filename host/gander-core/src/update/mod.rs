// SPDX-License-Identifier: Apache-2.0
//! Self-update, the OS-independent half (ADR-0010, `docs/specs/2026-12-10-self-update-and-search.md`
//! Part 1): the signed release manifest, version comparison, the signature check, the download
//! check and the anti-rollback rule. Fetching, installing and the UI live in `gander-host`.
//!
//! The order every client follows:
//!
//! 1. [`verify_manifest`]: the ECDSA P-256 / SHA-256 (DER) signature over the exact manifest
//!    bytes, against the public keys compiled in ([`trusted_keys`]), **before** the JSON is parsed.
//! 2. [`evaluate`]: `schema` 1, the component for this platform, "only newer" (semver,
//!    pre-releases never offered) and "never older than the highest version ever verified".
//! 3. [`DownloadCheck`]: the asset's size and SHA-256 must equal the manifest's before anything
//!    else happens with it.
//!
//! The release key lives in `release/update-key.pub.pem` and is compiled in from there. A test
//! key ([`testing`]) is trusted only by unit tests and by builds with the `test-hooks` feature.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

use base64::Engine as _;
use serde::{Deserialize, Serialize};

/// The manifest schema this client reads.
pub const SCHEMA: u32 = 1;

/// The GitHub repository releases come from (`owner/name`). A build constant, never a setting.
pub const REPOSITORY: &str = "arlofyi/Gander";

/// The manifest's asset name in a release.
pub const MANIFEST_ASSET: &str = "gander-manifest.json";

/// The detached signature's asset name in a release.
pub const SIGNATURE_ASSET: &str = "gander-manifest.json.sig";

/// Largest manifest accepted (bytes). The real one is under 2 KiB.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// Largest signature accepted (bytes). A DER ECDSA P-256 signature is at most 72 bytes.
pub const MAX_SIGNATURE_BYTES: usize = 256;

/// Largest asset accepted (bytes): 1 GiB. Real assets are 10 to 30 MiB.
pub const MAX_ASSET_BYTES: u64 = 1 << 30;

/// Longest release notes kept (characters); longer notes are cut, not refused.
pub const MAX_NOTES_CHARS: usize = 2000;

/// Component names in [`Manifest::components`].
pub mod component {
    /// The Linux host tarball (x86-64).
    pub const HOST_LINUX_X86_64: &str = "host-linux-x86_64";
    /// The Windows host MSI (x64).
    pub const HOST_WINDOWS_X64: &str = "host-windows-x64";
    /// The Android app APK.
    pub const ANDROID: &str = "android";
}

/// The host component for the platform this was compiled for, if releases carry one.
pub fn host_component() -> Option<&'static str> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(component::HOST_LINUX_X86_64)
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Some(component::HOST_WINDOWS_X64)
    } else {
        None
    }
}

/// What can go wrong with a manifest or a download.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateError {
    /// No compiled-in key verified the signature (or the signature is malformed).
    #[error("the release signature is not valid")]
    BadSignature,
    /// A manifest, signature or asset is larger than allowed.
    #[error("{what} is too large ({size} bytes)")]
    TooLarge {
        /// What was too large.
        what: &'static str,
        /// Its size, or the bytes seen so far.
        size: u64,
    },
    /// The manifest is not the JSON this client reads.
    #[error("the release manifest is not valid: {0}")]
    Manifest(String),
    /// The manifest has a schema this client does not read.
    #[error("the release manifest has schema {0}, this version reads schema {SCHEMA}")]
    Schema(u32),
    /// A version string is not `MAJOR.MINOR.PATCH[-pre][+build]`.
    #[error("not a version: {0:?}")]
    BadVersion(String),
    /// The component entry is unusable (asset name, size or hash).
    #[error("the release entry for {component} is not valid: {why}")]
    BadComponent {
        /// The component name.
        component: String,
        /// What is wrong.
        why: String,
    },
    /// The download's size differs from the manifest.
    #[error("the download has {got} bytes, the release says {expected}")]
    SizeMismatch {
        /// Size in the manifest.
        expected: u64,
        /// Size received.
        got: u64,
    },
    /// The download's SHA-256 differs from the manifest.
    #[error("the download does not match the release (SHA-256 differs)")]
    HashMismatch,
}

// ---------------------------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------------------------

/// A semantic version. Build metadata (`+...`) is accepted and ignored in comparisons.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    /// Major.
    pub major: u64,
    /// Minor.
    pub minor: u64,
    /// Patch.
    pub patch: u64,
    /// Pre-release identifiers (`rc.1`), empty for a release.
    pub pre: Vec<String>,
}

impl Version {
    /// Parses `1.2.3`, `1.2.3-rc.1`, `1.2.3+build.5`; a leading `v` is accepted.
    pub fn parse(text: &str) -> Result<Self, UpdateError> {
        let bad = || UpdateError::BadVersion(text.to_owned());
        let t = text.strip_prefix('v').unwrap_or(text);
        let t = t
            .split_once('+')
            .map_or(t, |(core, build)| if build.is_empty() { "" } else { core });
        let (core, pre) = match t.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (t, None),
        };
        let mut parts = core.split('.');
        let mut num = || -> Result<u64, UpdateError> {
            let p = parts.next().ok_or_else(bad)?;
            // No leading zeros, no signs: semver 2.0.0 section 2.
            if p.is_empty()
                || !p.bytes().all(|b| b.is_ascii_digit())
                || (p.len() > 1 && p.starts_with('0'))
            {
                return Err(bad());
            }
            p.parse().map_err(|_| bad())
        };
        let (major, minor, patch) = (num()?, num()?, num()?);
        if parts.next().is_some() {
            return Err(bad());
        }
        let pre = match pre {
            None => Vec::new(),
            Some(p) => {
                let ids: Vec<String> = p.split('.').map(str::to_owned).collect();
                if ids.iter().any(|i| {
                    i.is_empty() || !i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                }) {
                    return Err(bad());
                }
                ids
            }
        };
        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    /// Whether this is a pre-release (`1.2.3-rc.1`). Pre-releases are never offered.
    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // A pre-release sorts before its release.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => cmp_pre(&self.pre, &other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Semver 2.0.0 section 11: numeric identifiers numerically and below alphanumeric ones, then
/// the longer list wins.
fn cmp_pre(a: &[String], b: &[String]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    a.len().cmp(&b.len())
}

// ---------------------------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------------------------

/// `gander-manifest.json`, schema 1. Unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Always 1.
    pub schema: u32,
    /// The release version (`0.2.0`).
    pub version: String,
    /// The git tag (`v0.2.0`).
    pub tag: String,
    /// RFC 3339 publication time.
    pub published_at: String,
    /// Plain-text summary shown in the update prompt.
    #[serde(default)]
    pub notes: String,
    /// The artefacts, by component name ([`component`]). Unknown names are ignored, and so is an
    /// entry this client cannot read (a later layout for a component it does not use); see
    /// [`Manifest::unreadable`].
    #[serde(deserialize_with = "lenient_components")]
    pub components: BTreeMap<String, Component>,
    /// Names of component entries that did not have this client's layout (not serialised). Asking
    /// [`evaluate`] for one of them is an error rather than "no update".
    #[serde(skip)]
    pub unreadable: Vec<String>,
}

/// Reads each component entry on its own, so a malformed or future entry for another platform
/// cannot stop this one from updating. Unreadable names are kept in a sentinel entry
/// (`size == 0`, which no valid entry has) and moved to [`Manifest::unreadable`] by
/// [`Manifest::parse`].
fn lenient_components<'de, D>(d: D) -> Result<BTreeMap<String, Component>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(raw
        .into_iter()
        .map(|(name, value)| {
            let c = serde_json::from_value::<Component>(value).unwrap_or(Component {
                version: String::new(),
                asset: String::new(),
                size: 0,
                sha256: String::new(),
                version_code: None,
                signer_sha256: None,
            });
            (name, c)
        })
        .collect())
}

/// One artefact of a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    /// Its version.
    pub version: String,
    /// The release asset's file name.
    pub asset: String,
    /// Exact size in bytes.
    pub size: u64,
    /// SHA-256 of the asset, 64 hex digits.
    pub sha256: String,
    /// Android only: the `versionCode`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_code: Option<u64>,
    /// Android only: SHA-256 of the APK signing certificate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer_sha256: Option<String>,
}

impl Manifest {
    /// Parses verified manifest bytes. Checks the schema and the version; release notes longer
    /// than [`MAX_NOTES_CHARS`] are cut.
    pub fn parse(bytes: &[u8]) -> Result<Self, UpdateError> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        // The schema first, so a future layout is reported as such and not as broken JSON.
        #[derive(Deserialize)]
        struct Head {
            schema: u32,
        }
        let head: Head =
            serde_json::from_slice(bytes).map_err(|e| UpdateError::Manifest(e.to_string()))?;
        if head.schema != SCHEMA {
            return Err(UpdateError::Schema(head.schema));
        }
        let mut m: Manifest =
            serde_json::from_slice(bytes).map_err(|e| UpdateError::Manifest(e.to_string()))?;
        Version::parse(&m.version)?;
        let unreadable: Vec<String> = m
            .components
            .iter()
            .filter(|(_, c)| c.size == 0 && c.asset.is_empty())
            .map(|(n, _)| n.clone())
            .collect();
        for n in &unreadable {
            m.components.remove(n);
        }
        m.unreadable = unreadable;
        if m.notes.chars().count() > MAX_NOTES_CHARS {
            m.notes = m.notes.chars().take(MAX_NOTES_CHARS).collect();
        }
        Ok(m)
    }

    /// The parsed release version.
    pub fn release_version(&self) -> Result<Version, UpdateError> {
        Version::parse(&self.version)
    }
}

impl Component {
    /// Checks the entry: a plain asset file name, a size in range, a 64-digit hex SHA-256.
    pub fn validate(&self, name: &str) -> Result<(), UpdateError> {
        let bad = |why: &str| UpdateError::BadComponent {
            component: name.to_owned(),
            why: why.to_owned(),
        };
        Version::parse(&self.version)?;
        if !is_plain_asset_name(&self.asset) {
            return Err(bad("the asset name is not a plain file name"));
        }
        if self.size == 0 || self.size > MAX_ASSET_BYTES {
            return Err(bad("the size is out of range"));
        }
        if parse_sha256(&self.sha256).is_none() {
            return Err(bad("sha256 is not 64 hex digits"));
        }
        if let Some(s) = &self.signer_sha256
            && parse_sha256(s).is_none()
        {
            return Err(bad("signer_sha256 is not 64 hex digits"));
        }
        Ok(())
    }

    /// The expected SHA-256 (after [`Component::validate`]).
    pub fn digest(&self) -> Option<[u8; 32]> {
        parse_sha256(&self.sha256)
    }
}

/// `[A-Za-z0-9._-]+`, not starting with a dot: safe as a file name everywhere and the same
/// string GitHub shows as the asset name.
pub fn is_plain_asset_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// 64 hex digits (either case) to bytes.
pub fn parse_sha256(hex: &str) -> Option<[u8; 32]> {
    let b = hex.as_bytes();
    if b.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        let hi = (b[2 * i] as char).to_digit(16)?;
        let lo = (b[2 * i + 1] as char).to_digit(16)?;
        *o = u8::try_from(hi * 16 + lo).ok()?;
    }
    Some(out)
}

/// Lowercase hex of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// SHA-256 of `bytes`, lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, bytes).as_ref())
}

// ---------------------------------------------------------------------------------------------
// Keys and signatures
// ---------------------------------------------------------------------------------------------

/// The release public key (SPKI PEM), compiled in from `release/update-key.pub.pem`.
pub const RELEASE_KEY_PEM: &str = include_str!("../../../../release/update-key.pub.pem");

/// DER prefix of a P-256 `SubjectPublicKeyInfo` up to the uncompressed point: `SEQUENCE {
/// SEQUENCE { id-ecPublicKey, prime256v1 }, BIT STRING (0 unused bits) 04 ... }`.
const P256_SPKI_PREFIX: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// The body of the first PEM block labelled `label`, decoded. Lines outside the block (comments)
/// are ignored.
pub fn pem_decode(pem: &str, label: &str) -> Option<Vec<u8>> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = pem.find(&begin)? + begin.len();
    let stop = start + pem[start..].find(&end)?;
    let body: String = pem[start..stop]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD.decode(body).ok()
}

/// The 65-byte uncompressed point of a P-256 public key in SPKI PEM, or `None` if it is not one.
pub fn p256_point_from_spki_pem(pem: &str) -> Option<Vec<u8>> {
    let der = pem_decode(pem, "PUBLIC KEY")?;
    if der.len() != P256_SPKI_PREFIX.len() + 65 || !der.starts_with(&P256_SPKI_PREFIX) {
        return None;
    }
    let point = der[P256_SPKI_PREFIX.len()..].to_vec();
    (point[0] == 0x04).then_some(point)
}

/// Whether this build trusts the test key (unit tests, `test-hooks`). A release build never does;
/// the host also refuses its local test release source unless this is `true`.
pub const TEST_KEY_TRUSTED: bool = cfg!(any(test, feature = "test-hooks"));

/// The public keys a manifest signature is checked against: the release key, plus the test key
/// in unit tests and `test-hooks` builds. Several keys allow rotation; any one is enough.
pub fn trusted_keys() -> Vec<Vec<u8>> {
    let mut keys = Vec::new();
    // A broken key file must fail the build's tests, not silently trust nothing.
    if let Some(k) = p256_point_from_spki_pem(RELEASE_KEY_PEM) {
        keys.push(k);
    }
    #[cfg(any(test, feature = "test-hooks"))]
    if let Some(k) = p256_point_from_spki_pem(testing::TEST_PUBLIC_KEY_PEM) {
        keys.push(k);
    }
    keys
}

/// Verifies `signature` (DER ECDSA P-256 / SHA-256) over the exact `manifest` bytes with any of
/// `keys` (uncompressed points), then parses the manifest. Nothing is parsed before the
/// signature holds.
pub fn verify_manifest_with(
    manifest: &[u8],
    signature: &[u8],
    keys: &[Vec<u8>],
) -> Result<Manifest, UpdateError> {
    if manifest.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::TooLarge {
            what: "the manifest",
            size: manifest.len() as u64,
        });
    }
    if signature.len() > MAX_SIGNATURE_BYTES {
        return Err(UpdateError::TooLarge {
            what: "the signature",
            size: signature.len() as u64,
        });
    }
    let ok = keys.iter().any(|k| {
        ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_ASN1, k)
            .verify(manifest, signature)
            .is_ok()
    });
    if !ok {
        return Err(UpdateError::BadSignature);
    }
    Manifest::parse(manifest)
}

/// [`verify_manifest_with`] against [`trusted_keys`].
pub fn verify_manifest(manifest: &[u8], signature: &[u8]) -> Result<Manifest, UpdateError> {
    verify_manifest_with(manifest, signature, &trusted_keys())
}

// ---------------------------------------------------------------------------------------------
// The offer decision
// ---------------------------------------------------------------------------------------------

/// What a verified manifest means for one component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// A newer release of the component: offer it.
    Update {
        /// Its version.
        version: Version,
        /// The entry (validated).
        component: Component,
    },
    /// The component is not newer than what runs.
    UpToDate,
    /// The release has no entry for this component.
    NoComponent,
    /// The release is a pre-release (never offered).
    PreRelease,
    /// The manifest is older than one verified before: a replayed old manifest, ignored.
    Replayed {
        /// The highest version verified before.
        highest_seen: Version,
    },
}

/// Decides what `manifest` (already verified) offers for `component` to a client running
/// `running`, given the highest release version it ever verified. The caller stores
/// `max(highest_seen, manifest version)` afterwards, whatever the outcome.
pub fn evaluate(
    manifest: &Manifest,
    component: &str,
    running: &Version,
    highest_seen: Option<&Version>,
) -> Result<Offer, UpdateError> {
    let release = manifest.release_version()?;
    if let Some(seen) = highest_seen
        && release < *seen
    {
        return Ok(Offer::Replayed {
            highest_seen: seen.clone(),
        });
    }
    if release.is_prerelease() {
        return Ok(Offer::PreRelease);
    }
    if manifest.unreadable.iter().any(|n| n == component) {
        return Err(UpdateError::BadComponent {
            component: component.to_owned(),
            why: "the entry does not have the schema 1 layout".to_owned(),
        });
    }
    let Some(entry) = manifest.components.get(component) else {
        return Ok(Offer::NoComponent);
    };
    entry.validate(component)?;
    let version = Version::parse(&entry.version)?;
    if version.is_prerelease() {
        return Ok(Offer::PreRelease);
    }
    if version > *running {
        Ok(Offer::Update {
            version,
            component: entry.clone(),
        })
    } else {
        Ok(Offer::UpToDate)
    }
}

// ---------------------------------------------------------------------------------------------
// Download check
// ---------------------------------------------------------------------------------------------

/// Streams a download through SHA-256 and a byte count; [`DownloadCheck::finish`] compares both
/// with the manifest. Refuses more bytes than the manifest's size as soon as they arrive.
pub struct DownloadCheck {
    expected_size: u64,
    expected: [u8; 32],
    seen: u64,
    ctx: ring::digest::Context,
}

impl fmt::Debug for DownloadCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DownloadCheck")
            .field("expected_size", &self.expected_size)
            .field("seen", &self.seen)
            .finish_non_exhaustive()
    }
}

impl DownloadCheck {
    /// A check for `component` (named `name`, for errors).
    pub fn new(name: &str, component: &Component) -> Result<Self, UpdateError> {
        component.validate(name)?;
        let expected = component
            .digest()
            .ok_or_else(|| UpdateError::BadComponent {
                component: name.to_owned(),
                why: "sha256 is not 64 hex digits".to_owned(),
            })?;
        Ok(Self {
            expected_size: component.size,
            expected,
            seen: 0,
            ctx: ring::digest::Context::new(&ring::digest::SHA256),
        })
    }

    /// Feeds the next chunk.
    pub fn update(&mut self, chunk: &[u8]) -> Result<(), UpdateError> {
        self.seen += chunk.len() as u64;
        if self.seen > self.expected_size {
            return Err(UpdateError::SizeMismatch {
                expected: self.expected_size,
                got: self.seen,
            });
        }
        self.ctx.update(chunk);
        Ok(())
    }

    /// Bytes fed so far.
    pub fn seen(&self) -> u64 {
        self.seen
    }

    /// The size and hash must both match.
    pub fn finish(self) -> Result<(), UpdateError> {
        if self.seen != self.expected_size {
            return Err(UpdateError::SizeMismatch {
                expected: self.expected_size,
                got: self.seen,
            });
        }
        if self.ctx.finish().as_ref() != self.expected {
            return Err(UpdateError::HashMismatch);
        }
        Ok(())
    }
}

/// Checks a whole download held in memory.
pub fn check_download(name: &str, component: &Component, bytes: &[u8]) -> Result<(), UpdateError> {
    let mut c = DownloadCheck::new(name, component)?;
    c.update(bytes)?;
    c.finish()
}

// ---------------------------------------------------------------------------------------------
// Test key
// ---------------------------------------------------------------------------------------------

/// The test signing key: trusted only by unit tests and `test-hooks` builds, so integration
/// tests can serve a local signed release. Never trusted by a release build.
#[cfg(any(test, feature = "test-hooks"))]
pub mod testing {
    /// The test private key (PKCS#8 PEM). Not a secret: it is only ever trusted by test builds.
    pub const TEST_PRIVATE_KEY_PEM: &str = include_str!("test-key.pk8.pem");

    /// The test public key (SPKI PEM).
    pub const TEST_PUBLIC_KEY_PEM: &str = include_str!("test-key.pub.pem");

    /// Signs `bytes` with the test key (DER ECDSA P-256 / SHA-256, as `openssl dgst -sha256
    /// -sign` writes it).
    pub fn sign(bytes: &[u8]) -> Vec<u8> {
        let pkcs8 = super::pem_decode(TEST_PRIVATE_KEY_PEM, "PRIVATE KEY").expect("test key PEM");
        let rng = ring::rand::SystemRandom::new();
        let key = ring::signature::EcdsaKeyPair::from_pkcs8(
            &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            &pkcs8,
            &rng,
        )
        .expect("test key");
        key.sign(&rng, bytes).expect("sign").as_ref().to_vec()
    }

    /// Signs with a key generated now (trusted by nobody): the "other key" case.
    pub fn sign_with_untrusted_key(bytes: &[u8]) -> Vec<u8> {
        let rng = ring::rand::SystemRandom::new();
        let alg = &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING;
        let pkcs8 = ring::signature::EcdsaKeyPair::generate_pkcs8(alg, &rng).expect("generate");
        let key = ring::signature::EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng)
            .expect("generated key");
        key.sign(&rng, bytes).expect("sign").as_ref().to_vec()
    }
}

#[cfg(test)]
mod tests;
