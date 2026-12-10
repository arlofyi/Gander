// SPDX-License-Identifier: Apache-2.0
//! Runs `protocol/test-vectors/search.json` against `gander_core::search`.

use gander_core::search::{NameQuery, Relevance, fold};

fn vectors() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../protocol/test-vectors/search.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("search.json")).unwrap()
}

#[test]
fn fold_vectors() {
    let v = vectors();
    for f in v["fold"].as_array().unwrap() {
        assert_eq!(
            fold(f["input"].as_str().unwrap()),
            f["expect"].as_str().unwrap(),
            "{}",
            f["id"]
        );
    }
}

#[test]
fn relevance_vectors() {
    let v = vectors();
    for t in v["vectors"].as_array().unwrap() {
        let q = NameQuery::new(t["query"].as_str().unwrap()).unwrap();
        let got = q.relevance(&fold(t["name"].as_str().unwrap()));
        let want = t["relevance"].as_str().map(|r| match r {
            "exact" => Relevance::Exact,
            "prefix" => Relevance::Prefix,
            "word_starts" => Relevance::WordStarts,
            "substring" => Relevance::Substring,
            other => panic!("unknown relevance {other}"),
        });
        assert_eq!(got, want, "{}", t["id"]);
    }
}
