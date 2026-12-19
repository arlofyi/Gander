// SPDX-License-Identifier: Apache-2.0
//! Release assets (ADR-0010, `docs/specs/2026-12-10-self-update-and-search.md` Part 1).
//!
//! ```text
//! cargo xtask linux-package [--no-build] [--out-dir <dir>]
//! cargo xtask release-manifest --version X.Y.Z --dir <assets dir> [--apk-signer-sha256 <hex>]
//!                              [--notes-file <file>]
//! ```
//!
//! `linux-package` writes `gander-host-X.Y.Z-linux-x86_64.tar.gz` (default `target/release-assets/`):
//! one top folder `gander-X.Y.Z/` holding only plain files, the ones `install-linux` installs
//! (`gander-host`, `gander-render`, the app icon as SVG and hicolor PNGs), `LICENSE` and the
//! licence texts of the bundled fonts (`Inter-LICENSE.txt`, `JetBrainsMono-OFL.txt`; plain files
//! in the top folder, because the self-update refuses sub-folders). Entry
//! names are relative, owner and group are 0 with no names, the time is `SOURCE_DATE_EPOCH` (or
//! 0) and the gzip header carries no file name or time, so nothing of the build machine is in it.
//!
//! `release-manifest` writes `<dir>/gander-manifest.json` (schema 1) from the asset files it
//! finds there: their sizes and SHA-256. It does not sign; CI signs the exact bytes with
//! `openssl dgst -sha256 -sign` (`.github/workflows/release.yml`).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use gander_core::update::{Component, Manifest, Version, component, sha256_hex};

use crate::proc::{display_path, workspace_root};

/// The workspace version (the release version).
pub fn workspace_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// `gander-host-X.Y.Z-linux-x86_64.tar.gz`.
pub fn linux_asset(version: &str) -> String {
    format!("gander-host-{version}-linux-x86_64.tar.gz")
}

/// `Gander-X.Y.Z-x64.msi`.
pub fn windows_asset(version: &str) -> String {
    format!("Gander-{version}-x64.msi")
}

/// `gander-android-X.Y.Z.apk`.
pub fn android_asset(version: &str) -> String {
    format!("gander-android-{version}.apk")
}

/// `major*10000 + minor*100 + patch`.
pub fn version_code(v: &Version) -> Result<u64> {
    if v.minor > 99 || v.patch > 99 {
        bail!("{v}: minor and patch must be below 100 for the versionCode scheme");
    }
    Ok(v.major * 10_000 + v.minor * 100 + v.patch)
}

fn source_date_epoch() -> u64 {
    std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// The licence texts of the fonts embedded in the host, as archive entries (name, mode, bytes).
/// They sit directly in the top folder: the self-update (`update::linux`) accepts plain files
/// there and nothing else, so a `licenses/` sub-folder would make every update fail.
pub fn font_licenses(root: &Path) -> Result<Vec<(String, u32, Vec<u8>)>> {
    crate::notices::FONT_LICENSES
        .iter()
        .map(|(file, _)| {
            let path = root.join(crate::notices::FONT_DIR).join(file);
            let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
            Ok(((*file).to_owned(), 0o644, bytes))
        })
        .collect()
}

/// The tarball bytes for `files` (name, mode, contents) under `gander-<version>/`.
pub fn tarball(version: &str, files: &[(String, u32, Vec<u8>)], mtime: u64) -> Result<Vec<u8>> {
    let gz = flate2::GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), flate2::Compression::best());
    let mut b = tar::Builder::new(gz);
    b.mode(tar::HeaderMode::Deterministic);
    let top = format!("gander-{version}");
    let header = |kind: tar::EntryType, mode: u32, size: u64| {
        let mut h = tar::Header::new_ustar();
        h.set_entry_type(kind);
        h.set_mode(mode);
        h.set_size(size);
        h.set_mtime(mtime);
        h.set_uid(0);
        h.set_gid(0);
        h
    };
    let mut dir = header(tar::EntryType::Directory, 0o755, 0);
    b.append_data(&mut dir, format!("{top}/"), std::io::empty())?;
    let mut sorted: Vec<&(String, u32, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, mode, data) in sorted {
        if !gander_core::update::is_plain_asset_name(name) {
            bail!("{name:?} is not a plain file name");
        }
        let mut h = header(tar::EntryType::Regular, *mode, data.len() as u64);
        b.append_data(&mut h, format!("{top}/{name}"), data.as_slice())?;
    }
    let gz = b.into_inner()?;
    Ok(gz.finish()?)
}

/// `cargo xtask linux-package`.
pub fn run_linux_package(args: &[String]) -> Result<ExitCode> {
    let mut build = true;
    let mut out_dir: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--no-build" => build = false,
            "--out-dir" => out_dir = Some(it.next().context("--out-dir needs a value")?.into()),
            other => bail!("unknown option {other} (linux-package [--no-build] [--out-dir <dir>])"),
        }
    }
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        bail!("linux-package packages the x86-64 Linux host; run it on Linux x86-64");
    }
    let version = workspace_version();
    let release = if build {
        crate::linux_install::build_release()?
    } else {
        crate::host::target_dir().join("release")
    };
    let root = workspace_root();
    let mut files = Vec::new();
    for name in crate::linux_install::BINARIES {
        let p = release.join(name);
        let bytes = std::fs::read(&p).with_context(|| {
            format!("read {} (build it first, or drop --no-build)", p.display())
        })?;
        files.push((name.to_owned(), 0o755, bytes));
    }
    let app = crate::linux_install::APP_ID;
    files.push((
        format!("{app}.svg"),
        0o644,
        std::fs::read(root.join("brand/gander-app-icon.svg"))
            .context("read brand/gander-app-icon.svg")?,
    ));
    for (size, png) in crate::icons::hicolor_pngs(&root)? {
        files.push((format!("{app}-{size}.png"), 0o644, png));
    }
    files.push((
        "LICENSE".to_owned(),
        0o644,
        std::fs::read(root.join("LICENSE")).context("read LICENSE")?,
    ));
    files.extend(font_licenses(&root)?);
    let bytes = tarball(version, &files, source_date_epoch())?;
    let dir = out_dir.unwrap_or_else(|| crate::host::target_dir().join("release-assets"));
    std::fs::create_dir_all(&dir)?;
    let out = dir.join(linux_asset(version));
    std::fs::write(&out, &bytes).with_context(|| format!("write {}", out.display()))?;
    println!(
        "wrote {} ({} bytes, sha256 {})",
        display_path(&out),
        bytes.len(),
        sha256_hex(&bytes)
    );
    for (name, mode, data) in &files {
        println!(
            "  gander-{version}/{name} ({:o}, {} bytes)",
            mode,
            data.len()
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Debug, Default)]
struct ManifestOptions {
    version: Option<String>,
    dir: Option<PathBuf>,
    apk_signer: Option<String>,
    notes_file: Option<PathBuf>,
}

fn component_for(path: &Path, version: &Version) -> Result<Component> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    Ok(Component {
        version: version.to_string(),
        asset: path
            .file_name()
            .context("no file name")?
            .to_string_lossy()
            .into_owned(),
        size: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
        version_code: None,
        signer_sha256: None,
    })
}

/// The manifest for the assets in `dir`.
fn build_manifest(o: &ManifestOptions, published_at: &str) -> Result<Manifest> {
    let text = o.version.as_deref().context("--version is required")?;
    let version = Version::parse(text).map_err(|e| anyhow::anyhow!("{e}"))?;
    if version.is_prerelease() {
        bail!("{version} is a pre-release; clients never install those, so no manifest is made");
    }
    let dir = o.dir.as_deref().context("--dir is required")?;
    let v = version.to_string();
    let mut components = std::collections::BTreeMap::new();
    let linux = dir.join(linux_asset(&v));
    if linux.is_file() {
        components.insert(
            component::HOST_LINUX_X86_64.to_owned(),
            component_for(&linux, &version)?,
        );
    }
    let msi = dir.join(windows_asset(&v));
    if msi.is_file() {
        components.insert(
            component::HOST_WINDOWS_X64.to_owned(),
            component_for(&msi, &version)?,
        );
    }
    let apk = dir.join(android_asset(&v));
    if apk.is_file() {
        let signer = o
            .apk_signer
            .as_deref()
            .context("the APK is there: pass --apk-signer-sha256 <hex>")?
            .replace(':', "")
            .to_ascii_lowercase();
        if gander_core::update::parse_sha256(&signer).is_none() {
            bail!("--apk-signer-sha256 is not 64 hex digits");
        }
        let mut c = component_for(&apk, &version)?;
        c.version_code = Some(version_code(&version)?);
        c.signer_sha256 = Some(signer);
        components.insert(component::ANDROID.to_owned(), c);
    }
    if components.is_empty() {
        bail!(
            "no release asset in {}: expected {}, {} or {}",
            dir.display(),
            linux_asset(&v),
            windows_asset(&v),
            android_asset(&v)
        );
    }
    let notes = match &o.notes_file {
        Some(f) => std::fs::read_to_string(f)
            .with_context(|| format!("read {}", f.display()))?
            .trim()
            .to_owned(),
        None => format!("Gander {v}."),
    };
    let notes: String = notes
        .chars()
        .take(gander_core::update::MAX_NOTES_CHARS)
        .collect();
    Ok(Manifest {
        schema: gander_core::update::SCHEMA,
        version: v.clone(),
        tag: format!("v{v}"),
        published_at: published_at.to_owned(),
        notes,
        components,
        unreadable: Vec::new(),
    })
}

/// RFC 3339 UTC for `secs` since the epoch.
fn rfc3339(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    // Civil from days (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// `cargo xtask release-manifest`.
pub fn run_release_manifest(args: &[String]) -> Result<ExitCode> {
    let mut o = ManifestOptions::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--version" => o.version = Some(val()?.clone()),
            "--dir" => o.dir = Some(val()?.into()),
            "--apk-signer-sha256" => o.apk_signer = Some(val()?.clone()),
            "--notes-file" => o.notes_file = Some(val()?.into()),
            other => bail!(
                "unknown option {other} (release-manifest --version X.Y.Z --dir <dir> \
                 [--apk-signer-sha256 <hex>] [--notes-file <file>])"
            ),
        }
    }
    let now = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        });
    let manifest = build_manifest(&o, &rfc3339(now))?;
    let mut bytes = serde_json::to_vec_pretty(&manifest)?;
    bytes.push(b'\n');
    // What clients parse must be what was written.
    let back = Manifest::parse(&bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    if back.components.len() != manifest.components.len() {
        bail!("the manifest does not read back");
    }
    let dir = o.dir.as_deref().context("--dir is required")?;
    let out = dir.join(gander_core::update::MANIFEST_ASSET);
    let mut f = std::fs::File::create(&out).with_context(|| format!("create {}", out.display()))?;
    f.write_all(&bytes)?;
    println!("wrote {}", display_path(&out));
    for (name, c) in &manifest.components {
        println!(
            "  {name}: {} ({} bytes, sha256 {})",
            c.asset, c.size, c.sha256
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "gander-release-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn version_codes_follow_the_scheme() {
        assert_eq!(
            version_code(&Version::parse("0.2.0").unwrap()).unwrap(),
            200
        );
        assert_eq!(
            version_code(&Version::parse("1.2.3").unwrap()).unwrap(),
            10_203
        );
        assert!(version_code(&Version::parse("1.100.0").unwrap()).is_err());
    }

    #[test]
    fn times_are_rfc3339_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_796_979_600), "2026-12-11T09:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn the_tarball_has_one_top_folder_of_plain_files_and_no_machine_details() {
        let files = vec![
            ("gander-render".to_owned(), 0o755, b"r".to_vec()),
            ("gander-host".to_owned(), 0o755, b"h".to_vec()),
        ];
        let a = tarball("0.2.0", &files, 0).unwrap();
        assert_eq!(a, tarball("0.2.0", &files, 0).unwrap(), "deterministic");
        let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(a.as_slice()));
        let names: Vec<(String, bool, u64, u64)> = ar
            .entries()
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let h = e.header();
                (
                    e.path().unwrap().to_string_lossy().into_owned(),
                    h.entry_type().is_file(),
                    h.uid().unwrap(),
                    h.mtime().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            names,
            vec![
                ("gander-0.2.0/".to_owned(), false, 0, 0),
                ("gander-0.2.0/gander-host".to_owned(), true, 0, 0),
                ("gander-0.2.0/gander-render".to_owned(), true, 0, 0),
            ]
        );
        // The gzip header: no name flag, zero time.
        assert_eq!(&a[..4], &[0x1f, 0x8b, 8, 0]);
        assert_eq!(&a[4..8], &[0, 0, 0, 0]);
        assert!(tarball("0.2.0", &[("../x".to_owned(), 0o644, Vec::new())], 0).is_err());
    }

    #[test]
    fn the_font_licences_ship_as_plain_files_the_self_update_accepts() {
        let licenses = font_licenses(&workspace_root()).unwrap();
        let names: Vec<&str> = licenses.iter().map(|(n, _, _)| n.as_str()).collect();
        assert_eq!(names, ["Inter-LICENSE.txt", "JetBrainsMono-OFL.txt"]);
        let mut files = vec![("gander-host".to_owned(), 0o755, b"h".to_vec())];
        files.extend(licenses);
        // The same rule `update::linux::unpack` applies: plain names directly in the top folder.
        let tar = tarball("0.2.0", &files, 0).unwrap();
        let mut ar = tar::Archive::new(flate2::read::GzDecoder::new(tar.as_slice()));
        let mut seen = Vec::new();
        for e in ar.entries().unwrap() {
            let e = e.unwrap();
            let path = e.path().unwrap().to_string_lossy().into_owned();
            if e.header().entry_type().is_file() {
                let name = path.strip_prefix("gander-0.2.0/").unwrap();
                assert!(gander_core::update::is_plain_asset_name(name), "{path}");
                seen.push(name.to_owned());
            }
        }
        assert_eq!(
            seen,
            ["Inter-LICENSE.txt", "JetBrainsMono-OFL.txt", "gander-host"]
        );
        // A licenses/ sub-folder is refused at build time, which is why there is none.
        assert!(
            tarball(
                "0.2.0",
                &[("licenses/Inter-LICENSE.txt".to_owned(), 0o644, vec![])],
                0
            )
            .is_err()
        );
    }

    #[test]
    fn the_manifest_lists_what_is_there_with_sizes_and_hashes() {
        let dir = tmp();
        std::fs::write(dir.join(linux_asset("0.2.0")), b"linux").unwrap();
        std::fs::write(dir.join(android_asset("0.2.0")), b"apk").unwrap();
        let mut o = ManifestOptions {
            version: Some("0.2.0".into()),
            dir: Some(dir.clone()),
            ..Default::default()
        };
        assert!(build_manifest(&o, "x").is_err(), "the APK needs its signer");
        o.apk_signer = Some("AB:".repeat(31) + "AB");
        let m = build_manifest(&o, "2026-12-11T09:00:00Z").unwrap();
        assert_eq!(m.schema, 1);
        assert_eq!(m.tag, "v0.2.0");
        let l = &m.components[component::HOST_LINUX_X86_64];
        assert_eq!(l.size, 5);
        assert_eq!(l.sha256, sha256_hex(b"linux"));
        let a = &m.components[component::ANDROID];
        assert_eq!(a.version_code, Some(200));
        assert_eq!(a.signer_sha256.as_deref(), Some("ab".repeat(32).as_str()));
        assert!(!m.components.contains_key(component::HOST_WINDOWS_X64));
        // The JSON is what clients parse.
        let bytes = serde_json::to_vec_pretty(&m).unwrap();
        let back = Manifest::parse(&bytes).unwrap();
        assert_eq!(back, m);
        assert!(!String::from_utf8(bytes).unwrap().contains("unreadable"));
        o.version = Some("0.3.0-rc.1".into());
        assert!(build_manifest(&o, "x").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
