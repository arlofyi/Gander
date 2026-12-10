// SPDX-License-Identifier: Apache-2.0
//! The only outbound HTTP the host makes (ADR-0010): `GET` the latest GitHub release of
//! [`REPOSITORY`], its manifest and signature, and one asset.
//!
//! - Every URL, including each redirect target, must be `https` on `api.github.com`,
//!   `github.com` or a `*.githubusercontent.com` host (port 443). Redirects are followed by hand
//!   (at most [`MAX_REDIRECTS`]) so each hop is checked.
//! - The request carries `User-Agent: Gander-Updater/<version>` and nothing else: no `Accept`,
//!   no `Accept-Encoding`, no cookies, no proxy from the environment, no identifiers.
//! - TLS is rustls (ring) against the operating system's trust store.
//! - Response bodies are read with a size cap; an asset is streamed through
//!   [`gander_core::update::DownloadCheck`] into a file.
//! - Test builds (`test-hooks`) can point the client at a plain-HTTP server on `127.0.0.1`
//!   ([`Source::local`]); a release build has no such switch.

use std::io::{Read as _, Write as _};
use std::sync::Arc;
use std::time::Duration;

use gander_core::update::{DownloadCheck, REPOSITORY, UpdateError};
use serde::Deserialize;

/// Most redirects followed for one request (GitHub uses one for an asset).
pub const MAX_REDIRECTS: usize = 5;

/// Largest `releases/latest` JSON read (bytes).
const MAX_RELEASE_JSON: u64 = 1024 * 1024;

/// Why a fetch failed.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    /// A URL is outside the allowlist.
    #[error("refused to fetch {0}: not a GitHub release address")]
    NotAllowed(String),
    /// Network or HTTP failure.
    #[error("could not reach GitHub: {0}")]
    Http(String),
    /// An unexpected status.
    #[error("GitHub answered {status} for {what}")]
    Status {
        /// The HTTP status.
        status: u16,
        /// What was asked for.
        what: &'static str,
    },
    /// The release JSON is not what GitHub returns.
    #[error("the release information is not valid: {0}")]
    Release(String),
    /// The manifest, signature or asset failed a check.
    #[error(transparent)]
    Update(#[from] UpdateError),
    /// Writing the download failed.
    #[error("could not save the download: {0}")]
    Io(#[from] std::io::Error),
}

/// Where releases are fetched from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    api_base: String,
    local: bool,
}

impl Source {
    /// GitHub: `https://api.github.com/repos/<REPOSITORY>/releases/latest`.
    pub fn github() -> Self {
        Self {
            api_base: "https://api.github.com".to_owned(),
            local: false,
        }
    }

    /// Test hook: a plain-HTTP server on `http://127.0.0.1:<port>` stands in for GitHub (API and
    /// asset downloads alike). Only `127.0.0.1` URLs are allowed then, nothing else. Refused
    /// unless this build trusts the test key ([`gander_core::update::TEST_KEY_TRUSTED`]: unit
    /// and integration tests, `test-hooks`), so a release build cannot be pointed elsewhere.
    pub fn local(base: &str) -> Result<Self, FetchError> {
        if !gander_core::update::TEST_KEY_TRUSTED {
            return Err(FetchError::NotAllowed(base.chars().take(200).collect()));
        }
        let base = base.trim_end_matches('/').to_owned();
        let s = Self {
            api_base: base.clone(),
            local: true,
        };
        s.check(&base)?;
        Ok(s)
    }

    /// The `releases/latest` URL.
    pub fn latest_url(&self) -> String {
        format!("{}/repos/{REPOSITORY}/releases/latest", self.api_base)
    }

    /// Whether `url` may be fetched.
    pub fn check(&self, url: &str) -> Result<(), FetchError> {
        let refuse = || FetchError::NotAllowed(url.chars().take(200).collect());
        let parts = split_url(url).ok_or_else(refuse)?;
        let ok = if self.local {
            parts.scheme == "http" && parts.host == "127.0.0.1"
        } else {
            parts.scheme == "https"
                && matches!(parts.port, None | Some(443))
                && is_github_host(parts.host)
        };
        if ok { Ok(()) } else { Err(refuse()) }
    }
}

/// `api.github.com`, `github.com` or `*.githubusercontent.com` (ASCII, case-insensitive).
pub fn is_github_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    if h == "api.github.com" || h == "github.com" {
        return true;
    }
    h.strip_suffix(".githubusercontent.com")
        .is_some_and(|label| {
            !label.is_empty()
                && label.split('.').all(|l| {
                    !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
        })
}

/// The parts of an absolute URL the allowlist needs.
#[derive(Debug, PartialEq, Eq)]
struct UrlParts<'a> {
    scheme: &'a str,
    host: &'a str,
    port: Option<u16>,
    /// From the first `/` on (`/` when empty).
    path: &'a str,
}

/// Splits `scheme://host[:port][/path]`. Refuses user info, IPv6 literals, spaces and controls.
fn split_url(url: &str) -> Option<UrlParts<'_>> {
    if url.len() > 4096 || url.bytes().any(|b| b <= b' ' || b == 0x7f || b == b'\\') {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    if authority.contains('@') || authority.contains('[') || authority.is_empty() {
        return None;
    }
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p.parse::<u16>().ok()?)),
        None => (authority, None),
    };
    if host.is_empty() {
        return None;
    }
    Some(UrlParts {
        scheme,
        host,
        port,
        path: if path.is_empty() { "/" } else { path },
    })
}

/// The redirect target `location` relative to `base` (absolute URL or absolute path only).
fn resolve_location(base: &str, location: &str) -> Option<String> {
    if location.contains("://") {
        return Some(location.to_owned());
    }
    if location.starts_with('/') && !location.starts_with("//") {
        let b = split_url(base)?;
        let origin_len = base.len() - b.path.len();
        // `split_url` gives `path` = "/" for a bare origin, which is not a suffix of it.
        let origin = if base[origin_len..] == *b.path {
            &base[..origin_len]
        } else {
            base
        };
        return Some(format!("{origin}{location}"));
    }
    None
}

/// One asset of a GitHub release (the fields Gander reads; the rest is ignored).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseAsset {
    /// File name.
    pub name: String,
    /// Size GitHub reports.
    #[serde(default)]
    pub size: u64,
    /// Where to download it.
    pub browser_download_url: String,
}

/// `GET /repos/{owner}/{repo}/releases/latest`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    /// The tag (`v0.2.0`).
    pub tag_name: String,
    /// Its assets.
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

impl Release {
    /// The asset named `name`.
    pub fn asset(&self, name: &str) -> Option<&ReleaseAsset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// The blocking client. Cheap to clone.
#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    source: Source,
    user_agent: Arc<str>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// `Gander-Updater/<version>`.
pub fn user_agent() -> String {
    format!("Gander-Updater/{}", env!("CARGO_PKG_VERSION"))
}

impl Client {
    /// A client for `source`.
    pub fn new(source: Source) -> Self {
        use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
        // The operating system's trust store (Windows certificate store, /etc/ssl/certs). Read
        // once per client; a client is made per check.
        let roots: Vec<Certificate<'static>> = rustls_native_certs::load_native_certs()
            .certs
            .iter()
            .map(|c| Certificate::from_der(c.as_ref()).to_owned())
            .collect();
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .root_certs(RootCerts::new_with_certs(&roots))
            .build();
        let ua = user_agent();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .proxy(None)
            .https_only(!source.local)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(ua.as_str())
            .accept("")
            .accept_encoding("")
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .build()
            .new_agent();
        Self {
            agent,
            source,
            user_agent: ua.into(),
        }
    }

    /// The source in use.
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// `GET url`, following up to [`MAX_REDIRECTS`] redirects, each target checked. Returns the
    /// final 200 response.
    fn get(
        &self,
        url: &str,
        what: &'static str,
    ) -> Result<ureq::http::Response<ureq::Body>, FetchError> {
        let mut url = url.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            self.source.check(&url)?;
            let resp = self
                .agent
                .get(&url)
                .call()
                .map_err(|e| FetchError::Http(e.to_string()))?;
            let status = resp.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let loc = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or(FetchError::Status { status, what })?;
                url = resolve_location(&url, loc)
                    .ok_or_else(|| FetchError::NotAllowed(loc.chars().take(200).collect()))?;
                continue;
            }
            if status != 200 {
                return Err(FetchError::Status { status, what });
            }
            return Ok(resp);
        }
        Err(FetchError::Http(format!("too many redirects for {what}")))
    }

    /// A small body, at most `limit` bytes.
    pub fn fetch_small(
        &self,
        url: &str,
        limit: u64,
        what: &'static str,
    ) -> Result<Vec<u8>, FetchError> {
        let mut resp = self.get(url, what)?;
        resp.body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => FetchError::Update(UpdateError::TooLarge {
                    what,
                    size: limit + 1,
                }),
                e => FetchError::Http(e.to_string()),
            })
    }

    /// The latest release of [`REPOSITORY`].
    pub fn latest_release(&self) -> Result<Release, FetchError> {
        let body = self.fetch_small(
            &self.source.latest_url(),
            MAX_RELEASE_JSON,
            "the latest release",
        )?;
        serde_json::from_slice(&body).map_err(|e| FetchError::Release(e.to_string()))
    }

    /// Streams `url` into `out` through `check` (size and SHA-256). `progress` gets the bytes
    /// written so far. The caller calls [`DownloadCheck::finish`].
    pub fn download(
        &self,
        url: &str,
        out: &mut std::fs::File,
        check: &mut DownloadCheck,
        limit: u64,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), FetchError> {
        let mut resp = self.get(url, "the update")?;
        // One byte over the limit is read so an oversized body is noticed by the check.
        let mut reader = resp
            .body_mut()
            .with_config()
            .limit(limit.saturating_add(1))
            .reader();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    // A body over the limit is a size mismatch, not a network error.
                    if check.seen() >= limit {
                        return Err(FetchError::Update(UpdateError::SizeMismatch {
                            expected: limit,
                            got: check.seen() + 1,
                        }));
                    }
                    return Err(FetchError::Http(e.to_string()));
                }
            };
            check.update(&buf[..n])?;
            out.write_all(&buf[..n])?;
            progress(check.seen());
        }
        out.flush()?;
        Ok(())
    }

    /// The user agent sent.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github_release_hosts_are_allowed() {
        let s = Source::github();
        for ok in [
            "https://api.github.com/repos/arlofyi/Gander/releases/latest",
            "https://github.com/arlofyi/Gander/releases/download/v0.2.0/gander-manifest.json",
            "https://objects.githubusercontent.com/github-production-release-asset/1?x=y",
            "https://release-assets.githubusercontent.com/a",
            "https://GitHub.com:443/a",
        ] {
            s.check(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
        }
        for bad in [
            "http://github.com/a",
            "https://github.com.evil.example/a",
            "https://evilgithub.com/a",
            "https://githubusercontent.com/a",
            "https://.githubusercontent.com/a",
            "https://a..githubusercontent.com/a",
            "https://evil.com/.githubusercontent.com",
            "https://github.com@evil.com/a",
            "https://github.com:8443/a",
            "https://127.0.0.1/a",
            "https://[::1]/a",
            "https://github.com/a b",
            "ftp://github.com/a",
            "github.com/a",
        ] {
            assert!(s.check(bad).is_err(), "{bad} was allowed");
        }
    }

    #[test]
    fn the_latest_url_is_the_repository_constant() {
        assert_eq!(
            Source::github().latest_url(),
            "https://api.github.com/repos/arlofyi/Gander/releases/latest"
        );
    }

    #[test]
    fn redirect_targets_resolve_absolute_urls_and_paths_only() {
        assert_eq!(
            resolve_location(
                "https://github.com/a/b",
                "https://objects.githubusercontent.com/x"
            ),
            Some("https://objects.githubusercontent.com/x".to_owned())
        );
        assert_eq!(
            resolve_location("https://github.com/a/b?q", "/c/d"),
            Some("https://github.com/c/d".to_owned())
        );
        assert_eq!(
            resolve_location("http://127.0.0.1:8080", "/c"),
            Some("http://127.0.0.1:8080/c".to_owned())
        );
        assert_eq!(
            resolve_location("https://github.com/a", "//evil.com/x"),
            None
        );
        assert_eq!(resolve_location("https://github.com/a", "relative"), None);
    }

    #[test]
    fn the_user_agent_names_only_the_updater_and_its_version() {
        assert_eq!(
            user_agent(),
            format!("Gander-Updater/{}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn release_json_ignores_unknown_fields() {
        let r: Release = serde_json::from_str(
            r#"{"tag_name":"v0.2.0","id":5,"assets":[{"name":"a","size":3,"browser_download_url":"https://github.com/a","uploader":{}}]}"#,
        )
        .unwrap();
        assert_eq!(r.asset("a").unwrap().size, 3);
        assert!(r.asset("b").is_none());
    }
}
