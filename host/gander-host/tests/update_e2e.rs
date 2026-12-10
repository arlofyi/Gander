// SPDX-License-Identifier: Apache-2.0
//! Self-update end to end on Linux (ADR-0010, spec Part 1): a local HTTP server stands in for
//! GitHub (the `releases/latest` JSON, a redirect per asset like `github.com` ->
//! `*.githubusercontent.com`, the manifest signed with the test key, its signature and the
//! tarball). The updater checks, downloads, verifies and installs into a temporary per-user
//! install whose "old" host is the real `gander-host` binary, so the real `--post-update-check`
//! watchdog starts the new host, or rolls back when it does not come up.
//!
//! The "new" binaries are small shell scripts: they answer `--version` and, started by the
//! watchdog, write (or, for the rollback case, do not write) the marker.
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gander_core::update::{Offer, Version, component, sha256_hex, testing};
use gander_host::update::linux::{self, INSTALL_JSON};
use gander_host::update::{Client, FetchError, Source, check_once, download_verified};

const NEW: &str = "0.9.0";

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "gander-update-e2e-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A minimal HTTP/1.1 server: `routes` maps a path to (status, headers, body). Records the
/// request header names of every request.
struct Server {
    base: String,
    seen_headers: Arc<Mutex<Vec<Vec<String>>>>,
}

type Routes = HashMap<String, (u16, Vec<(String, String)>, Vec<u8>)>;

fn serve(listener: TcpListener, routes: Routes) -> Server {
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let mut names = Vec::new();
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                    break;
                }
                if let Some((n, _)) = h.split_once(':') {
                    names.push(n.trim().to_ascii_lowercase());
                }
            }
            seen2.lock().unwrap().push(names);
            let (status, headers, body) =
                routes
                    .get(&path)
                    .cloned()
                    .unwrap_or((404, Vec::new(), b"not found".to_vec()));
            let mut head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n",
                body.len()
            );
            for (k, v) in headers {
                head.push_str(&format!("{k}: {v}\r\n"));
            }
            head.push_str("\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });
    Server {
        base,
        seen_headers: seen,
    }
}

/// A gzip tarball with `files` (name, mode, bytes) under `gander-<version>/`, plus a symlink
/// entry when `symlink`.
fn tarball(version: &str, files: &[(&str, u32, &[u8])], symlink: bool) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut b = tar::Builder::new(gz);
    let top = format!("gander-{version}");
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Directory);
    h.set_mode(0o755);
    h.set_size(0);
    b.append_data(&mut h, format!("{top}/"), std::io::empty())
        .unwrap();
    for (name, mode, data) in files {
        let mut h = tar::Header::new_gnu();
        h.set_mode(*mode);
        h.set_size(data.len() as u64);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, format!("{top}/{name}"), *data)
            .unwrap();
    }
    if symlink {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, format!("{top}/evil"), "/etc/passwd")
            .unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

/// The new host: `--version` answers; started by the watchdog it writes the marker (unless
/// `fail`) and a `ran-new` file, then exits.
fn new_host_script(version: &str, fail: bool) -> Vec<u8> {
    let start = if fail {
        "exit 1".to_owned()
    } else {
        // Marker first, then the evidence file: see `wait_for_watchdog`.
        "echo ok > \"$GANDER_UPDATE_MARKER\"\necho new > \"$(dirname \"$0\")/ran-new\"\nexit 0"
            .to_owned()
    };
    format!(
        "#!/bin/sh\nif [ -n \"$GANDER_UPDATE_MARKER\" ]; then\n{start}\nfi\n\
         if [ \"$1\" = --version ]; then echo \"gander-host {version}\"; exit 0; fi\nexit 0\n"
    )
    .into_bytes()
}

struct Release {
    server: Server,
    manifest: Vec<u8>,
}

/// Serves a release `tag` with `tar` as the Linux asset, its manifest signed by `sign`.
fn release(version: &str, tar: &[u8], sign: fn(&[u8]) -> Vec<u8>, tamper: bool) -> Release {
    let asset = format!("gander-host-{version}-linux-x86_64.tar.gz");
    let manifest = serde_json::to_vec_pretty(&serde_json::json!({
        "schema": 1,
        "version": version,
        "tag": format!("v{version}"),
        "published_at": "2026-12-11T09:00:00Z",
        "notes": "Test release.",
        "components": {
            component::HOST_LINUX_X86_64: {
                "version": version, "asset": asset, "size": tar.len(), "sha256": sha256_hex(tar)
            }
        }
    }))
    .unwrap();
    let sig = sign(&manifest);
    let served_tar = if tamper {
        let mut t = tar.to_vec();
        let last = t.len() - 1;
        t[last] ^= 0xff;
        t
    } else {
        tar.to_vec()
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut routes = Routes::new();
    let names = [
        ("gander-manifest.json", manifest.clone()),
        ("gander-manifest.json.sig", sig),
        (asset.as_str(), served_tar),
    ];
    for (name, body) in &names {
        // Like github.com -> *.githubusercontent.com: a redirect, then the bytes.
        routes.insert(
            format!("/download/{name}"),
            (
                302,
                vec![("Location".into(), format!("/objects/{name}"))],
                Vec::new(),
            ),
        );
        routes.insert(format!("/objects/{name}"), (200, Vec::new(), body.clone()));
    }
    let assets: Vec<_> = names
        .iter()
        .map(|(n, b)| {
            serde_json::json!({
                "name": n, "size": b.len(), "browser_download_url": format!("{base}/download/{n}")
            })
        })
        .collect();
    let latest = serde_json::to_vec(&serde_json::json!({
        "tag_name": format!("v{version}"), "assets": assets
    }))
    .unwrap();
    routes.insert(
        "/repos/arlofyi/Gander/releases/latest".into(),
        (200, Vec::new(), latest),
    );
    let server = serve(listener, routes);
    Release { server, manifest }
}

/// A per-user install in a temporary prefix: the real `gander-host` as the running ("old")
/// host, a stand-in `gander-render`, and `install.json` naming `old_version`.
fn old_install(old_version: &str) -> (PathBuf, PathBuf) {
    let prefix = tmp("prefix");
    let lib = prefix.join("lib").join("gander");
    std::fs::create_dir_all(&lib).unwrap();
    let real = PathBuf::from(env!("CARGO_BIN_EXE_gander-host"));
    std::fs::copy(&real, lib.join("gander-host")).unwrap();
    std::fs::write(lib.join("gander-render"), b"old render").unwrap();
    std::fs::write(
        lib.join(INSTALL_JSON),
        format!("{{\"kind\":\"linux-user\",\"version\":\"{old_version}\"}}\n"),
    )
    .unwrap();
    (prefix, lib)
}

fn running(v: &str) -> Version {
    Version::parse(v).unwrap()
}

fn marker_version(lib: &Path) -> String {
    linux::read_marker(lib).unwrap().version
}

/// Waits until `cond` holds (or `secs` pass).
fn wait_for(secs: u64, mut cond: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < until {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    cond()
}

fn host_tar(version: &str, fail: bool) -> Vec<u8> {
    let host = new_host_script(version, fail);
    tarball(
        version,
        &[
            ("gander-host", 0o755, &host),
            ("gander-render", 0o755, b"#!/bin/sh\nexit 0\n"),
            ("fyi.arlo.Gander.svg", 0o644, b"<svg/>"),
        ],
        false,
    )
}

/// Check, download, verify, install, and the real watchdog starts the new host.
#[test]
fn a_signed_release_installs_and_the_new_host_starts() {
    let tar = host_tar(NEW, false);
    let rel = release(NEW, &tar, testing::sign, false);
    let client = Client::new(Source::local(&rel.server.base).unwrap());
    let found = check_once(
        &client,
        component::HOST_LINUX_X86_64,
        &running("0.1.0"),
        None,
    )
    .unwrap();
    let Offer::Update {
        version,
        component: c,
    } = found.offer.clone()
    else {
        panic!("{found:?}")
    };
    assert_eq!(version.to_string(), NEW);
    assert_eq!(found.notes, "Test release.");
    let (prefix, lib) = old_install("0.1.0");
    let dl = prefix.join("data").join("update");
    let mut seen = 0;
    let file = download_verified(
        &client,
        component::HOST_LINUX_X86_64,
        &c,
        found.asset_url.as_deref().unwrap(),
        &dl,
        &mut |n| seen = n,
    )
    .unwrap();
    assert_eq!(seen, tar.len() as u64);
    assert_eq!(std::fs::read(&file).unwrap(), tar);
    // Only the user agent (and the Host line) went out, on every request.
    for names in rel.server.seen_headers.lock().unwrap().iter() {
        let mut n = names.clone();
        n.sort();
        assert_eq!(
            n,
            vec!["host".to_owned(), "user-agent".to_owned()],
            "{names:?}"
        );
    }

    let real_len = std::fs::metadata(lib.join("gander-host")).unwrap().len();
    linux::install_with(&lib, NEW, &file, &[], None).unwrap();
    // Swapped at once; the watchdog (the old, real binary) then starts the new host.
    assert_eq!(marker_version(&lib), NEW);
    assert_eq!(
        std::fs::metadata(lib.join("gander-host.old"))
            .unwrap()
            .len(),
        real_len
    );
    assert!(wait_for(40, || lib.join("ran-new").exists()
        && !lib.join(linux::MARKER_FILE).exists()));
    // Give the watchdog a moment to finish deciding, then nothing must have been rolled back.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(marker_version(&lib), NEW);
    assert_eq!(
        std::fs::read(lib.join("gander-host")).unwrap(),
        new_host_script(NEW, false)
    );
    assert!(!linux::staging_dir(&lib, NEW).exists());
    // What the new host does once it listens: `*.old` and staging leftovers go.
    std::fs::create_dir_all(linux::staging_dir(&lib, "0.0.1")).unwrap();
    linux::cleanup(&lib);
    assert!(!lib.join("gander-host.old").exists());
    assert!(!lib.join("gander-render.old").exists());
    assert!(!linux::staging_dir(&lib, "0.0.1").exists());
    std::fs::remove_dir_all(prefix).unwrap();
}

/// The new host does not come up: the watchdog restores the old binaries and `install.json`.
#[test]
fn a_new_host_that_fails_to_start_is_rolled_back() {
    let tar = host_tar(NEW, true);
    let rel = release(NEW, &tar, testing::sign, false);
    let client = Client::new(Source::local(&rel.server.base).unwrap());
    let found = check_once(
        &client,
        component::HOST_LINUX_X86_64,
        &running("0.1.0"),
        None,
    )
    .unwrap();
    let Offer::Update { component: c, .. } = found.offer.clone() else {
        panic!("{found:?}")
    };
    let (prefix, lib) = old_install("0.1.0");
    let real = std::fs::read(lib.join("gander-host")).unwrap();
    let file = download_verified(
        &client,
        "host",
        &c,
        found.asset_url.as_deref().unwrap(),
        &prefix.join("dl"),
        &mut |_| {},
    )
    .unwrap();
    // `--version` as the host arguments: the old host the watchdog starts again after the
    // rollback prints its version and exits.
    linux::install_with(&lib, NEW, &file, &["--version".to_owned()], None).unwrap();
    assert_eq!(marker_version(&lib), NEW);
    assert!(
        wait_for(45, || marker_version(&lib) == "0.1.0"
            && !lib.join("gander-host.old").exists()),
        "not rolled back"
    );
    assert_eq!(std::fs::read(lib.join("gander-host")).unwrap(), real);
    assert_eq!(
        std::fs::read(lib.join("gander-render")).unwrap(),
        b"old render"
    );
    assert!(!lib.join("ran-new").exists());
    std::fs::remove_dir_all(prefix).unwrap();
}

/// Nothing is installed when anything fails a check; the install folder is untouched.
#[test]
fn bad_releases_change_nothing() {
    let (prefix, lib) = old_install("0.1.0");
    let before = std::fs::read(lib.join("gander-host")).unwrap();

    // Signed by another key.
    let tar = host_tar(NEW, false);
    let rel = release(NEW, &tar, testing::sign_with_untrusted_key, false);
    let client = Client::new(Source::local(&rel.server.base).unwrap());
    let err = check_once(
        &client,
        component::HOST_LINUX_X86_64,
        &running("0.1.0"),
        None,
    );
    assert!(
        matches!(
            err,
            Err(FetchError::Update(
                gander_core::update::UpdateError::BadSignature
            ))
        ),
        "{err:?}"
    );

    // An older manifest than one verified before (replay).
    let rel = release(NEW, &tar, testing::sign, false);
    let client = Client::new(Source::local(&rel.server.base).unwrap());
    let r = check_once(
        &client,
        component::HOST_LINUX_X86_64,
        &running("0.1.0"),
        Some(&running("1.0.0")),
    )
    .unwrap();
    assert!(matches!(r.offer, Offer::Replayed { .. }), "{r:?}");
    let _ = rel.manifest.len();

    // A tampered download: hash mismatch, no file left.
    let rel = release(NEW, &tar, testing::sign, true);
    let client = Client::new(Source::local(&rel.server.base).unwrap());
    let r = check_once(
        &client,
        component::HOST_LINUX_X86_64,
        &running("0.1.0"),
        None,
    )
    .unwrap();
    let Offer::Update { component: c, .. } = r.offer.clone() else {
        panic!()
    };
    let dl = prefix.join("dl");
    let e = download_verified(
        &client,
        "host",
        &c,
        r.asset_url.as_deref().unwrap(),
        &dl,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(
        matches!(
            e,
            FetchError::Update(gander_core::update::UpdateError::HashMismatch)
        ),
        "{e}"
    );
    assert_eq!(std::fs::read_dir(&dl).unwrap().count(), 0);

    // A tarball with a link in it.
    let evil = prefix.join("evil.tar.gz");
    let host = new_host_script(NEW, false);
    std::fs::write(
        &evil,
        tarball(
            NEW,
            &[
                ("gander-host", 0o755, &host),
                ("gander-render", 0o755, b"x"),
            ],
            true,
        ),
    )
    .unwrap();
    assert!(matches!(
        linux::install_with(&lib, NEW, &evil, &[], None),
        Err(linux::InstallError::Package(_))
    ));
    // A path outside the top folder.
    let outside = prefix.join("outside.tar.gz");
    std::fs::write(
        &outside,
        tarball("0.0.1", &[("gander-host", 0o755, &host)], false),
    )
    .unwrap();
    assert!(linux::install_with(&lib, NEW, &outside, &[], None).is_err());
    // A binary that reports another version.
    let wrong = prefix.join("wrong.tar.gz");
    let other = new_host_script("0.8.0", false);
    std::fs::write(
        &wrong,
        tarball(
            NEW,
            &[
                ("gander-host", 0o755, &other),
                ("gander-render", 0o755, b"x"),
            ],
            false,
        ),
    )
    .unwrap();
    assert!(matches!(
        linux::install_with(&lib, NEW, &wrong, &[], None),
        Err(linux::InstallError::Version(_))
    ));
    // Missing worker.
    let missing = prefix.join("missing.tar.gz");
    std::fs::write(
        &missing,
        tarball(NEW, &[("gander-host", 0o755, &host)], false),
    )
    .unwrap();
    assert!(linux::install_with(&lib, NEW, &missing, &[], None).is_err());

    assert_eq!(std::fs::read(lib.join("gander-host")).unwrap(), before);
    assert_eq!(marker_version(&lib), "0.1.0");
    assert!(!lib.join("gander-host.old").exists());
    let leftovers: Vec<_> = std::fs::read_dir(&lib)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".staging"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    std::fs::remove_dir_all(prefix).unwrap();
}

/// The real binary answers `--version` with exactly what the install step checks.
#[test]
fn the_host_reports_its_version() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_gander-host"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut s = String::new();
    out.stdout.as_slice().read_to_string(&mut s).unwrap();
    assert_eq!(
        s.trim(),
        format!("gander-host {}", env!("CARGO_PKG_VERSION"))
    );
}

/// A release build cannot be pointed at another server; here (tests trust the test key) only
/// loopback plain HTTP is allowed besides GitHub.
#[test]
fn the_local_source_allows_only_loopback() {
    let s = Source::local("http://127.0.0.1:9").unwrap();
    assert!(s.check("http://127.0.0.1:9/x").is_ok());
    assert!(s.check("https://github.com/x").is_err());
    assert!(s.check("http://10.0.0.1/x").is_err());
    assert!(Source::local("http://example.com").is_err());
}
