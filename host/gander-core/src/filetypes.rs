// SPDX-License-Identifier: Apache-2.0
//! The extension groups behind the search `type` filter (S1): ONE table, used by the host's
//! index, its walk and the Windows Search path, and exported to
//! `protocol/test-vectors/filetypes.json` so the Android client filters older hosts' answers
//! with the same groups (a unit test keeps the file and this table in step).
//!
//! A group is a set of lower-case extensions without the dot. No extension is in two groups, so
//! an entry has at most one group. Folders have no group.

use std::fmt;

/// One extension group of the `type` search parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TypeGroup {
    /// Photos, pictures, camera raw files.
    Image,
    /// Video files.
    Video,
    /// Sound and music files.
    Audio,
    /// Word-processor documents and e-books (PDF is its own group).
    Document,
    /// PDF files.
    Pdf,
    /// Spreadsheets and delimited tables.
    Spreadsheet,
    /// Slide decks.
    Presentation,
    /// Plain and lightly marked-up text.
    Text,
    /// Source code, scripts, markup and data formats programmers edit.
    Code,
    /// Archives and disk images.
    Archive,
}

impl TypeGroup {
    /// Every group, in the order of the protocol's enum.
    pub const ALL: [TypeGroup; 10] = [
        TypeGroup::Image,
        TypeGroup::Video,
        TypeGroup::Audio,
        TypeGroup::Document,
        TypeGroup::Pdf,
        TypeGroup::Spreadsheet,
        TypeGroup::Presentation,
        TypeGroup::Text,
        TypeGroup::Code,
        TypeGroup::Archive,
    ];

    /// The query value.
    pub const fn as_str(self) -> &'static str {
        match self {
            TypeGroup::Image => "image",
            TypeGroup::Video => "video",
            TypeGroup::Audio => "audio",
            TypeGroup::Document => "document",
            TypeGroup::Pdf => "pdf",
            TypeGroup::Spreadsheet => "spreadsheet",
            TypeGroup::Presentation => "presentation",
            TypeGroup::Text => "text",
            TypeGroup::Code => "code",
            TypeGroup::Archive => "archive",
        }
    }

    /// Parses one query value (exact, lower case).
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.as_str() == value)
    }

    /// The group's extensions (lower case, no dot).
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            TypeGroup::Image => &[
                "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "webp", "tif", "tiff", "heic",
                "heif", "avif", "jxl", "svg", "ico", "psd", "xcf", "raw", "dng", "cr2", "cr3",
                "nef", "arw", "orf", "rw2", "raf",
            ],
            TypeGroup::Video => &[
                "mp4", "m4v", "mov", "mkv", "avi", "webm", "wmv", "flv", "mpg", "mpeg", "3gp",
                "mts", "m2ts", "vob", "ogv",
            ],
            TypeGroup::Audio => &[
                "mp3", "wav", "flac", "aac", "m4a", "ogg", "oga", "opus", "wma", "aif", "aiff",
                "mid", "midi", "amr",
            ],
            TypeGroup::Document => &[
                "doc", "docx", "docm", "dot", "dotx", "odt", "ott", "rtf", "pages", "wpd", "wps",
                "epub", "mobi",
            ],
            TypeGroup::Pdf => &["pdf"],
            TypeGroup::Spreadsheet => &[
                "xls", "xlsx", "xlsm", "xlsb", "xlt", "xltx", "ods", "ots", "numbers", "csv", "tsv",
            ],
            TypeGroup::Presentation => &[
                "ppt", "pptx", "pptm", "pps", "ppsx", "pot", "potx", "odp", "otp", "key",
            ],
            TypeGroup::Text => &[
                "txt", "text", "md", "markdown", "rst", "log", "nfo", "tex", "org", "adoc", "srt",
                "vtt",
            ],
            TypeGroup::Code => &[
                "rs", "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "java", "kt", "kts", "c", "h",
                "cpp", "cc", "cxx", "hpp", "hh", "cs", "go", "rb", "php", "swift", "m", "mm",
                "scala", "sh", "bash", "zsh", "fish", "ps1", "psm1", "bat", "cmd", "sql", "html",
                "htm", "css", "scss", "sass", "less", "json", "yaml", "yml", "toml", "xml", "ini",
                "cfg", "conf", "gradle", "lua", "pl", "r", "dart", "vue", "svelte", "ipynb",
            ],
            TypeGroup::Archive => &[
                "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz",
                "lzma", "cab", "iso", "dmg",
            ],
        }
    }

    /// The group of a lower-case extension, if any.
    pub fn of_ext(ext: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|g| g.extensions().contains(&ext))
    }

    /// The group of a file name (`None` for a folder, a dot-file without another dot, or an
    /// unknown extension). The extension is what follows the last `.`, lower-cased, as
    /// [`crate::path::ListedEntry::ext`] reads it.
    pub fn of_name(name: &str) -> Option<Self> {
        match name.rfind('.') {
            Some(i) if i > 0 && i + 1 < name.len() => Self::of_ext(&name[i + 1..].to_lowercase()),
            _ => None,
        }
    }
}

impl fmt::Display for TypeGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A `type` value that names no group.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown type {0:?}")]
pub struct UnknownType(pub String);

/// Parses the comma list of the `type` parameter: every item must be a group; empty items, a
/// repeated item and upper case are refused, so a typo is an error, not an empty filter.
pub fn parse_type_list(value: &str) -> Result<Vec<TypeGroup>, UnknownType> {
    let mut out = Vec::new();
    for item in value.split(',') {
        let g = TypeGroup::parse(item).ok_or_else(|| UnknownType(item.to_owned()))?;
        if out.contains(&g) {
            return Err(UnknownType(item.to_owned()));
        }
        out.push(g);
    }
    out.sort();
    Ok(out)
}

/// The table as the JSON object written to `protocol/test-vectors/filetypes.json` (without the
/// classification vectors, which the file adds by hand).
pub fn groups_json() -> serde_json::Value {
    serde_json::Value::Array(
        TypeGroup::ALL
            .iter()
            .map(|g| {
                serde_json::json!({
                    "id": g.as_str(),
                    "extensions": g.extensions(),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_extension_is_in_two_groups_and_all_are_lower_case() {
        let mut seen = HashSet::new();
        for g in TypeGroup::ALL {
            for e in g.extensions() {
                assert!(seen.insert(*e), "{e} is in two groups");
                assert_eq!(*e, e.to_lowercase(), "{e}");
                assert!(!e.contains('.'), "{e}");
            }
        }
    }

    #[test]
    fn names_and_values() {
        for g in TypeGroup::ALL {
            assert_eq!(TypeGroup::parse(g.as_str()), Some(g));
        }
        assert_eq!(TypeGroup::of_name("Holiday.JPG"), Some(TypeGroup::Image));
        assert_eq!(TypeGroup::of_name("report.final.pdf"), Some(TypeGroup::Pdf));
        assert_eq!(TypeGroup::of_name(".bashrc"), None);
        assert_eq!(TypeGroup::of_name("Makefile"), None);
        assert_eq!(TypeGroup::of_name("trailing."), None);
        assert_eq!(TypeGroup::of_name("x.unknownext"), None);
    }

    #[test]
    fn type_lists() {
        assert_eq!(
            parse_type_list("pdf,image").unwrap(),
            vec![TypeGroup::Image, TypeGroup::Pdf]
        );
        for bad in ["", "pdf,", "PDF", "pdf,pdf", "images", "pdf,,image"] {
            assert!(parse_type_list(bad).is_err(), "{bad:?}");
        }
    }

    /// The exported file carries exactly this table, and its classification vectors hold.
    #[test]
    fn the_vector_file_matches_the_table() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../protocol/test-vectors/filetypes.json"
        );
        let text = std::fs::read_to_string(path).expect("filetypes.json");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            v["groups"],
            groups_json(),
            "protocol/test-vectors/filetypes.json is out of step with gander_core::filetypes; \
             regenerate its \"groups\" from groups_json()"
        );
        for vector in v["vectors"].as_array().unwrap() {
            let name = vector["name"].as_str().unwrap();
            let want = vector["group"]
                .as_str()
                .map(|s| TypeGroup::parse(s).unwrap());
            let got = if vector["kind"] == "dir" {
                None
            } else {
                TypeGroup::of_name(name)
            };
            assert_eq!(got, want, "{}", vector["id"]);
        }
    }
}
