// SPDX-License-Identifier: Apache-2.0
use super::*;

const SHA: &str = "4f5a1e0e3c0d3e2c4b8e7a9d1c2b3a4f5e6d7c8b9a0f1e2d3c4b5a6978695a4b";

fn manifest_json(version: &str, host_version: &str) -> String {
    format!(
        r#"{{
  "schema": 1,
  "version": "{version}",
  "tag": "v{version}",
  "published_at": "2026-12-11T09:00:00Z",
  "notes": "Fixes and the update prompt.",
  "future_field": {{"ignored": true}},
  "components": {{
    "host-linux-x86_64": {{ "version": "{host_version}", "asset": "gander-host-{host_version}-linux-x86_64.tar.gz", "size": 9123456, "sha256": "{SHA}", "extra": 1 }},
    "host-windows-x64":  {{ "version": "{host_version}", "asset": "Gander-{host_version}-x64.msi", "size": 8034567, "sha256": "{SHA}" }},
    "android":           {{ "version": "{host_version}", "version_code": 200, "asset": "gander-android-{host_version}.apk", "size": 21000000, "sha256": "{SHA}", "signer_sha256": "{SHA}" }},
    "host-plan9-mips":   {{ "anything": "goes" , "version": "x"}}
  }}
}}"#
    )
}

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

#[test]
fn the_release_key_parses_and_is_trusted() {
    assert!(p256_point_from_spki_pem(RELEASE_KEY_PEM).is_some());
    let keys = trusted_keys();
    // Release key plus the test key (cfg(test)).
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn a_good_signature_verifies_and_the_manifest_parses() {
    let body = manifest_json("0.2.0", "0.2.0");
    let sig = testing::sign(body.as_bytes());
    let m = verify_manifest(body.as_bytes(), &sig).unwrap();
    assert_eq!(m.schema, 1);
    assert_eq!(m.version, "0.2.0");
    assert_eq!(m.tag, "v0.2.0");
    let a = &m.components[component::ANDROID];
    assert_eq!(a.version_code, Some(200));
    assert_eq!(a.signer_sha256.as_deref(), Some(SHA));
}

#[test]
fn a_bad_or_foreign_signature_is_refused_before_parsing() {
    let body = manifest_json("0.2.0", "0.2.0");
    // Garbage.
    assert_eq!(
        verify_manifest(body.as_bytes(), b"not a signature"),
        Err(UpdateError::BadSignature)
    );
    // Empty.
    assert_eq!(
        verify_manifest(body.as_bytes(), b""),
        Err(UpdateError::BadSignature)
    );
    // Another key.
    let other = testing::sign_with_untrusted_key(body.as_bytes());
    assert_eq!(
        verify_manifest(body.as_bytes(), &other),
        Err(UpdateError::BadSignature)
    );
    // A signature by the test key is refused by a client that trusts only the release key.
    let sig = testing::sign(body.as_bytes());
    let release_only = vec![p256_point_from_spki_pem(RELEASE_KEY_PEM).unwrap()];
    assert_eq!(
        verify_manifest_with(body.as_bytes(), &sig, &release_only),
        Err(UpdateError::BadSignature)
    );
    // Not even broken JSON is reported: the signature comes first.
    let junk = b"{ not json";
    assert_eq!(verify_manifest(junk, b"x"), Err(UpdateError::BadSignature));
}

#[test]
fn tampered_bytes_fail_the_signature() {
    let body = manifest_json("0.2.0", "0.2.0");
    let sig = testing::sign(body.as_bytes());
    let tampered = body.replace("9123456", "9123457");
    assert_eq!(
        verify_manifest(tampered.as_bytes(), &sig),
        Err(UpdateError::BadSignature)
    );
    // One trailing byte is enough.
    let mut extra = body.clone().into_bytes();
    extra.push(b'\n');
    assert_eq!(
        verify_manifest(&extra, &sig),
        Err(UpdateError::BadSignature)
    );
}

#[test]
fn oversized_inputs_are_refused() {
    let big = vec![b' '; MAX_MANIFEST_BYTES + 1];
    assert!(matches!(
        verify_manifest(&big, b"x"),
        Err(UpdateError::TooLarge { .. })
    ));
    let sig = vec![0u8; MAX_SIGNATURE_BYTES + 1];
    assert!(matches!(
        verify_manifest(b"{}", &sig),
        Err(UpdateError::TooLarge { .. })
    ));
}

#[test]
fn another_schema_is_reported_as_such() {
    let body = manifest_json("0.2.0", "0.2.0").replace("\"schema\": 1", "\"schema\": 2");
    let sig = testing::sign(body.as_bytes());
    assert_eq!(
        verify_manifest(body.as_bytes(), &sig),
        Err(UpdateError::Schema(2))
    );
}

#[test]
fn long_notes_are_cut() {
    let long = "a".repeat(MAX_NOTES_CHARS + 50);
    let body = manifest_json("0.2.0", "0.2.0").replace("Fixes and the update prompt.", &long);
    let m = Manifest::parse(body.as_bytes()).unwrap();
    assert_eq!(m.notes.chars().count(), MAX_NOTES_CHARS);
}

#[test]
fn versions_compare_by_semver() {
    assert!(v("0.2.0") > v("0.1.1"));
    assert!(v("0.10.0") > v("0.9.9"));
    assert!(v("1.0.0") > v("1.0.0-rc.1"));
    assert!(v("1.0.0-rc.2") > v("1.0.0-rc.1"));
    assert!(v("1.0.0-rc.10") > v("1.0.0-rc.2"));
    assert!(v("1.0.0-beta") > v("1.0.0-alpha.1"));
    assert!(v("1.0.0-alpha.1") > v("1.0.0-alpha"));
    assert!(v("1.0.0-alpha.beta") > v("1.0.0-alpha.1"));
    assert_eq!(v("v1.2.3"), v("1.2.3"));
    assert_eq!(v("1.2.3+build.7").cmp(&v("1.2.3")), Ordering::Equal);
    assert!(v("1.2.3-rc.1").is_prerelease());
    assert!(!v("1.2.3").is_prerelease());
    assert_eq!(v("1.2.3-rc.1").to_string(), "1.2.3-rc.1");
    for bad in [
        "",
        "1",
        "1.2",
        "1.2.3.4",
        "01.2.3",
        "1.2.x",
        "1.2.3-",
        "1.2.3-a..b",
        "1.2.3+",
        "-1.2.3",
        "1.2.3-ä",
    ] {
        assert!(Version::parse(bad).is_err(), "{bad:?} parsed");
    }
}

fn evaluated(manifest_version: &str, host: &str, running: &str, seen: Option<&str>) -> Offer {
    let m = Manifest::parse(manifest_json(manifest_version, host).as_bytes()).unwrap();
    evaluate(
        &m,
        component::HOST_LINUX_X86_64,
        &v(running),
        seen.map(v).as_ref(),
    )
    .unwrap()
}

#[test]
fn only_newer_releases_are_offered() {
    match evaluated("0.2.0", "0.2.0", "0.1.1", None) {
        Offer::Update { version, component } => {
            assert_eq!(version, v("0.2.0"));
            assert_eq!(component.asset, "gander-host-0.2.0-linux-x86_64.tar.gz");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(evaluated("0.2.0", "0.2.0", "0.2.0", None), Offer::UpToDate);
    // Older than what runs: never offered (a downgrade).
    assert_eq!(evaluated("0.2.0", "0.2.0", "0.3.0", None), Offer::UpToDate);
}

#[test]
fn pre_releases_are_never_offered() {
    assert_eq!(
        evaluated("0.3.0-rc.1", "0.3.0-rc.1", "0.2.0", None),
        Offer::PreRelease
    );
    // A release whose component is a pre-release.
    assert_eq!(
        evaluated("0.3.0", "0.3.0-rc.1", "0.2.0", None),
        Offer::PreRelease
    );
}

#[test]
fn an_older_manifest_than_one_seen_is_a_replay() {
    assert_eq!(
        evaluated("0.2.0", "0.2.0", "0.1.1", Some("0.3.0")),
        Offer::Replayed {
            highest_seen: v("0.3.0")
        }
    );
    // The same version again is fine.
    assert!(matches!(
        evaluated("0.2.0", "0.2.0", "0.1.1", Some("0.2.0")),
        Offer::Update { .. }
    ));
}

#[test]
fn a_missing_component_means_no_update() {
    let m = Manifest::parse(manifest_json("0.2.0", "0.2.0").as_bytes()).unwrap();
    assert_eq!(
        evaluate(&m, "host-macos-arm64", &v("0.1.0"), None).unwrap(),
        Offer::NoComponent
    );
    // Unknown components (even malformed ones) are ignored as long as nobody asks for them.
    assert_eq!(m.components.len(), 3);
    assert_eq!(m.unreadable, vec!["host-plan9-mips".to_owned()]);
    assert!(matches!(
        evaluate(&m, "host-plan9-mips", &v("0.1.0"), None),
        Err(UpdateError::BadComponent { .. })
    ));
}

#[test]
fn unsafe_component_entries_are_refused() {
    let base = manifest_json("0.2.0", "0.2.0");
    for (from, to) in [
        (
            "gander-host-0.2.0-linux-x86_64.tar.gz",
            "../gander-host-0.2.0-linux-x86_64.tar.gz",
        ),
        ("gander-host-0.2.0-linux-x86_64.tar.gz", ".hidden"),
        ("gander-host-0.2.0-linux-x86_64.tar.gz", "a/b"),
        ("\"size\": 9123456", "\"size\": 0"),
    ] {
        let body = base.replacen(from, to, 1);
        let m = Manifest::parse(body.as_bytes()).unwrap();
        assert!(
            matches!(
                evaluate(&m, component::HOST_LINUX_X86_64, &v("0.1.0"), None),
                Err(UpdateError::BadComponent { .. })
            ),
            "{to}"
        );
    }
    let short = base.replacen(SHA, "abcd", 1);
    let m = Manifest::parse(short.as_bytes()).unwrap();
    assert!(evaluate(&m, component::HOST_LINUX_X86_64, &v("0.1.0"), None).is_err());
}

#[test]
fn a_download_must_match_size_and_hash() {
    let data = b"the release tarball".to_vec();
    let good = Component {
        version: "0.2.0".into(),
        asset: "a.tar.gz".into(),
        size: data.len() as u64,
        sha256: sha256_hex(&data),
        version_code: None,
        signer_sha256: None,
    };
    check_download("c", &good, &data).unwrap();
    // Upper-case hex is the same hash.
    let upper = Component {
        sha256: good.sha256.to_uppercase(),
        ..good.clone()
    };
    check_download("c", &upper, &data).unwrap();
    // One byte changed.
    let mut tampered = data.clone();
    tampered[0] ^= 1;
    assert_eq!(
        check_download("c", &good, &tampered),
        Err(UpdateError::HashMismatch)
    );
    // Short and long.
    assert!(matches!(
        check_download("c", &good, &data[..data.len() - 1]),
        Err(UpdateError::SizeMismatch { .. })
    ));
    let mut long = data.clone();
    long.push(0);
    assert!(matches!(
        check_download("c", &good, &long),
        Err(UpdateError::SizeMismatch { .. })
    ));
    // Streaming refuses the extra byte as it arrives.
    let mut c = DownloadCheck::new("c", &good).unwrap();
    c.update(&data).unwrap();
    assert!(c.update(b"x").is_err());
}

#[test]
fn the_host_component_matches_the_build() {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(host_component(), Some(component::HOST_LINUX_X86_64));
    }
}

#[test]
fn asset_names_are_plain() {
    assert!(is_plain_asset_name("Gander-0.2.0-x64.msi"));
    assert!(!is_plain_asset_name(""));
    assert!(!is_plain_asset_name(".."));
    assert!(!is_plain_asset_name("a b"));
    assert!(!is_plain_asset_name("a\\b"));
}

/// `protocol/test-vectors/update.json` (shared with the Android client): every vector must
/// verify or fail exactly as it says, against the test key in the file.
#[test]
fn the_shared_update_vectors_hold() {
    let text = include_str!("../../../../protocol/test-vectors/update.json");
    let doc: serde_json::Value = serde_json::from_str(text).unwrap();
    let key = p256_point_from_spki_pem(doc["test_public_key_pem"].as_str().unwrap()).unwrap();
    assert_eq!(
        Some(&key),
        p256_point_from_spki_pem(testing::TEST_PUBLIC_KEY_PEM).as_ref()
    );
    let mut n = 0;
    for vec in doc["vectors"].as_array().unwrap() {
        let id = vec["id"].as_str().unwrap();
        match vec["kind"].as_str().unwrap() {
            "signature" => {
                let manifest = vec["manifest"].as_str().unwrap();
                let sig = base64::engine::general_purpose::STANDARD
                    .decode(vec["signature_b64"].as_str().unwrap())
                    .unwrap();
                let ok =
                    verify_manifest_with(manifest.as_bytes(), &sig, std::slice::from_ref(&key));
                assert_eq!(ok.is_ok(), vec["valid"].as_bool().unwrap(), "{id}: {ok:?}");
            }
            "version" => {
                let a = v(vec["a"].as_str().unwrap());
                let b = v(vec["b"].as_str().unwrap());
                let want = match vec["cmp"].as_str().unwrap() {
                    "<" => Ordering::Less,
                    "=" => Ordering::Equal,
                    _ => Ordering::Greater,
                };
                assert_eq!(a.cmp(&b), want, "{id}");
            }
            "offer" => {
                let m = Manifest::parse(vec["manifest"].as_str().unwrap().as_bytes()).unwrap();
                let seen = vec["highest_seen"].as_str().map(v);
                let offer = evaluate(
                    &m,
                    vec["component"].as_str().unwrap(),
                    &v(vec["running"].as_str().unwrap()),
                    seen.as_ref(),
                )
                .unwrap();
                let got = match offer {
                    Offer::Update { .. } => "update",
                    Offer::UpToDate => "up_to_date",
                    Offer::NoComponent => "no_component",
                    Offer::PreRelease => "pre_release",
                    Offer::Replayed { .. } => "replayed",
                };
                assert_eq!(got, vec["expect"].as_str().unwrap(), "{id}");
            }
            other => panic!("{id}: unknown kind {other}"),
        }
        n += 1;
    }
    assert!(n >= 20, "{n} vectors");
}
