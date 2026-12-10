// SPDX-License-Identifier: Apache-2.0
//! Content search on Linux through GNOME LocalSearch (S1, `scope=content`).
//!
//! LocalSearch (the Tracker 3 miner, `localsearch` CLI) indexes the text of files in the folders
//! the user chose in GNOME Settings. Gander only READS it, through its command-line tool run as
//! the user (no shell; the tool talks to the miner on the session bus):
//!
//! - `localsearch index` lists the indexed folders ([`parse_index_listing`]). A share folder
//!   inside one of them can be searched for content.
//! - `localsearch search -l <n> -o <offset> -- <terms>` returns one `file://` URI per line. Every
//!   URI is UNTRUSTED: it is decoded ([`uri_to_path`]), must lie below the searched folder's real
//!   path ([`relative_rest`]), and the rest is resolved again by the caller through the path
//!   resolver and the listing filter, exactly like a Windows Search row (`api/indexed.rs`).
//!
//! The host never changes LocalSearch's configuration by itself. [`LocalSearch::add_folder`]
//! (`localsearch index --add --recursive <root>`) runs only when the owner clicks the button on
//! the Shares page.
//!
//! On other systems every call answers "not available".

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the folder list is reused.
const FOLDERS_TTL: Duration = Duration::from_secs(60);
/// How long one `localsearch` run may take.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(5);
/// Most terms sent.
const MAX_TERMS: usize = 8;
/// Most output read from one run.
const MAX_OUTPUT: u64 = 8 << 20;

/// A folder LocalSearch indexes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedFolder {
    /// Absolute path.
    pub path: PathBuf,
    /// Sub-folders are indexed too.
    pub recursive: bool,
}

/// Whether a folder can be searched for content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// LocalSearch is not installed or does not answer.
    Unavailable,
    /// The folder is inside an indexed folder.
    Covered,
    /// LocalSearch runs, but not on this folder.
    NotCovered,
}

/// The indexed folders as last read (`None`: the tool was not usable).
type Folders = Option<Arc<Vec<IndexedFolder>>>;

/// The LocalSearch command-line tool.
#[derive(Debug)]
pub struct LocalSearch {
    program: PathBuf,
    folders: Mutex<Option<(Instant, Folders)>>,
}

impl Default for LocalSearch {
    fn default() -> Self {
        Self::with_program("localsearch")
    }
}

impl LocalSearch {
    /// The tool on `PATH`.
    pub fn system() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Another program (tests).
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            folders: Mutex::new(None),
        }
    }

    /// The indexed folders (cached for a minute); `None` when the tool is not usable.
    pub fn folders(&self) -> Option<Arc<Vec<IndexedFolder>>> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let mut cache = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, v)) = cache.as_ref()
            && at.elapsed() < FOLDERS_TTL
        {
            return v.clone();
        }
        let v = match run(&self.program, &["index"], RUN_TIMEOUT) {
            Ok(out) => Some(Arc::new(parse_index_listing(&out))),
            Err(e) => {
                tracing::debug!(error = %e, "localsearch is not usable");
                None
            }
        };
        *cache = Some((Instant::now(), v.clone()));
        v
    }

    /// Whether `dir` (an absolute, real path) can be searched for content.
    pub fn coverage(&self, dir: &Path) -> Coverage {
        match self.folders() {
            None => Coverage::Unavailable,
            Some(f) if covers(&f, dir) => Coverage::Covered,
            Some(_) => Coverage::NotCovered,
        }
    }

    /// One page of LocalSearch results for `terms`, as paths (UNTRUSTED). Fails when the tool
    /// fails, times out or `terms` is empty.
    pub fn query(&self, terms: &[String], limit: u32, offset: u64) -> io::Result<Vec<PathBuf>> {
        if !cfg!(target_os = "linux") {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "localsearch is Linux only",
            ));
        }
        if terms.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no search terms",
            ));
        }
        let limit = limit.to_string();
        let offset = offset.to_string();
        let mut args = vec!["search", "-l", &limit, "-o", &offset, "--"];
        args.extend(terms.iter().map(String::as_str));
        let out = run(&self.program, &args, RUN_TIMEOUT)?;
        Ok(out.lines().filter_map(uri_to_path).collect())
    }

    /// Asks LocalSearch to index `root` and everything below it (the owner clicked the button).
    pub fn add_folder(&self, root: &Path) -> io::Result<()> {
        if !cfg!(target_os = "linux") {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "localsearch is Linux only",
            ));
        }
        if !root.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the folder must be an absolute path",
            ));
        }
        let root = root
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path is not UTF-8"))?;
        run(
            &self.program,
            &["index", "--add", "--recursive", root],
            RUN_TIMEOUT,
        )?;
        *self.folders.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }
}

/// Runs the tool without a shell, reads at most [`MAX_OUTPUT`] of its standard output and kills
/// it after `timeout`. A non-zero exit is an error.
fn run(program: &Path, args: &[&str], timeout: Duration) -> io::Result<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new(program)
        .args(args)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no stdout"))?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.take(MAX_OUTPUT).read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "localsearch timed out",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let out = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(io::Error::other(format!(
            "localsearch exited with {status}"
        )));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Removes ANSI escape sequences (`ESC [ ... letter`).
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// Reads `localsearch index` output: a header line, then one folder per line, its path padded
/// to a column and a `*` in the Recursive column for recursive folders.
pub fn parse_index_listing(text: &str) -> Vec<IndexedFolder> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = strip_ansi(line);
        let line = line.trim_end();
        if !line.starts_with('/') {
            continue;
        }
        let (path, recursive) = match line.strip_suffix('*') {
            Some(p) => (p.trim_end(), true),
            None => (line, false),
        };
        out.push(IndexedFolder {
            path: PathBuf::from(path),
            recursive,
        });
    }
    out
}

/// Whether `dir` is inside a recursive indexed folder or is a non-recursive one.
pub fn covers(folders: &[IndexedFolder], dir: &Path) -> bool {
    folders.iter().any(|f| {
        if f.recursive {
            dir.starts_with(&f.path)
        } else {
            dir == f.path
        }
    })
}

/// The search terms sent to LocalSearch: the runs of letters and digits of the text, lower case,
/// at most [`MAX_TERMS`]. Nothing else reaches the tool's full-text syntax, and no term starts
/// with `-` (an option).
pub fn search_terms(needle: &str) -> Vec<String> {
    needle
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .take(MAX_TERMS)
        .collect()
}

/// A `file://` URI line as a path: `file://` (or `file://localhost`) plus an absolute,
/// percent-encoded path. Anything else (another scheme, another host, a NUL, a bad escape) is
/// `None`.
pub fn uri_to_path(line: &str) -> Option<PathBuf> {
    let line = line.trim_end_matches(['\r', '\n']);
    let rest = line
        .strip_prefix("file://")
        .map(|r| r.strip_prefix("localhost").unwrap_or(r))?;
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = percent_decode(rest)?;
    if bytes.contains(&0) {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(bytes).ok().map(PathBuf::from)
    }
}

fn percent_decode(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3)?;
            let hi = (hex[0] as char).to_digit(16)?;
            let lo = (hex[1] as char).to_digit(16)?;
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(out)
}

/// The part of `file` below `dir` as `/`-separated UTF-8 (UNTRUSTED: resolve it), compared by
/// whole components. `None` when `file` is not strictly below `dir`, or a component is not a
/// plain UTF-8 name (`..`, `.` and the like never pass).
pub fn relative_rest(dir: &Path, file: &Path) -> Option<String> {
    let rest = file.strip_prefix(dir).ok()?;
    let mut parts = Vec::new();
    for c in rest.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_str()?),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_listing() {
        let text = "\u{1b}[0;1;39mPath                                                         Recursive          \u{1b}[0m\n\
                    /home/me                                                     \u{1b}[0;1;39m*\u{1b}[0m\n\
                    /srv/My Docs                                                 \n\n";
        assert_eq!(
            parse_index_listing(text),
            vec![
                IndexedFolder {
                    path: "/home/me".into(),
                    recursive: true
                },
                IndexedFolder {
                    path: "/srv/My Docs".into(),
                    recursive: false
                },
            ]
        );
    }

    #[test]
    fn coverage() {
        let f = parse_index_listing("/home/me *\n/srv/one\n");
        assert!(covers(&f, Path::new("/home/me")));
        assert!(covers(&f, Path::new("/home/me/Docs/x")));
        assert!(!covers(&f, Path::new("/home/meow")));
        assert!(covers(&f, Path::new("/srv/one")));
        assert!(!covers(&f, Path::new("/srv/one/sub")));
        assert!(!covers(&f, Path::new("/srv")));
    }

    #[test]
    fn uris() {
        assert_eq!(
            uri_to_path("file:///home/me/My%20Docs/r%C3%A9sum%C3%A9.pdf"),
            Some(PathBuf::from("/home/me/My Docs/r\u{e9}sum\u{e9}.pdf"))
        );
        assert_eq!(
            uri_to_path("file://localhost/a/b"),
            Some(PathBuf::from("/a/b"))
        );
        for bad in [
            "",
            "file:relative",
            "file://otherhost/a",
            "http://x/a",
            "file:///a%00b",
            "file:///a%zz",
            "file:///a%2",
            "urn:uuid:1",
        ] {
            assert_eq!(uri_to_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn rests() {
        let dir = Path::new("/srv/share/docs");
        assert_eq!(
            relative_rest(dir, Path::new("/srv/share/docs/a/b.txt")).as_deref(),
            Some("a/b.txt")
        );
        assert_eq!(relative_rest(dir, Path::new("/srv/share/docs")), None);
        assert_eq!(relative_rest(dir, Path::new("/srv/share/docs2/a")), None);
        assert_eq!(relative_rest(dir, Path::new("/srv/share/x")), None);
        assert_eq!(
            relative_rest(dir, Path::new("/srv/share/docs/../x")),
            None,
            "a parent component never passes"
        );
    }

    #[test]
    fn terms() {
        assert_eq!(
            search_terms("Budget-2026 plan"),
            vec!["budget", "2026", "plan"]
        );
        assert_eq!(search_terms("--help"), vec!["help"]);
        assert_eq!(search_terms("\"* OR ()"), vec!["or"]);
        assert!(search_terms("-- ;").is_empty());
        assert_eq!(search_terms(&"w ".repeat(30)).len(), MAX_TERMS);
    }

    #[test]
    fn a_missing_tool_is_unavailable() {
        let ls = LocalSearch::with_program("/nonexistent/localsearch-for-gander-tests");
        assert_eq!(ls.coverage(Path::new("/tmp")), Coverage::Unavailable);
        assert!(ls.query(&["x".into()], 10, 0).is_err());
    }
}
