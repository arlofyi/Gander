// SPDX-License-Identifier: Apache-2.0
//! Linux handler resolution for the Stream launch policy (ADR-0009 #10; stream-launch-policy
//! spec, step 2). Nothing here runs a program, `xdg-open`, `gio` or a shell: the freedesktop
//! files are read and parsed.
//!
//! 1. The file type: the extension is looked up in the shared-mime-info glob table
//!    (`mime/globs2` in the XDG data directories; the highest weight wins). Content sniffing is
//!    not done, as on Windows (the extension decides).
//! 2. The handler: `mimeapps.list` (`$XDG_CONFIG_HOME`, `$XDG_CONFIG_DIRS`, then
//!    `$XDG_DATA_HOME/applications`, `$XDG_DATA_DIRS/applications`, each first as
//!    `<desktop>-mimeapps.list` for every `$XDG_CURRENT_DESKTOP` entry): `[Default Applications]`,
//!    then `[Added Associations]`, then `mimeinfo.cache`, minus `[Removed Associations]`. The first
//!    desktop id whose `.desktop` file exists, is an `Application`, is not `Hidden`, has an `Exec`
//!    and is not refused (below) is the handler.
//! 3. The handler's identity is its **desktop file** ([`HandlerInfo::exe`] is the canonical path of
//!    the `.desktop` file, [`HandlerInfo::package_family_name`] its desktop id). On Linux one
//!    program can be many apps (`/usr/bin/flatpak` runs every Flatpak), so the program path alone
//!    must never identify an approved app. [`HandlerInfo::command`] is the `Exec` value; there is
//!    no code signing, so the signature is always [`Signature::Unsigned`].
//!
//! # Refused (fail closed, in addition to the policy's own lists)
//!
//! - Files ([`refused_file`], [`LINUX_REFUSED_EXTENSIONS`]): ELF executables (by magic), any file
//!   with an execute bit, `#!` scripts, `.desktop` entries, AppImages, `.deb`/`.rpm`/`.run`/`.sh`,
//!   Flatpak and Snap bundles and references, shared objects, and the extensions the policy
//!   already refuses (macro-enabled Office documents included). The resolver answers "no handler"
//!   for a refused extension; the host should also call [`refused_file`] on the resolved file
//!   (the launch does it again before anything runs).
//! - Handlers ([`refused_handler`]): `Terminal=true` entries; shells, interpreters, terminals,
//!   package installers, privilege tools and `xdg-open`-style dispatchers as the program; and
//!   web browsers (the policy's isolated-browser launch knows only the Windows browsers, so on
//!   Linux a browser handler would open the owner's own profile: refused until that exists).

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use gander_core::policy::{
    AssocError, AssociationResolver, HandlerInfo, PolicyEnvironment, Signature,
};

/// Extensions refused on Linux on top of the policy's step-1 list (lower case, no dot).
pub const LINUX_REFUSED_EXTENSIONS: &[&str] = &[
    "desktop",
    "appimage",
    "deb",
    "rpm",
    "run",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ksh",
    "csh",
    "flatpak",
    "flatpakref",
    "flatpakrepo",
    "snap",
    "so",
    "ko",
    "bin",
    "elf",
    "out",
    "pl",
    "py",
    "rb",
    "php",
    "lua",
    "tcl",
    "pkg",
    "apk",
    "xpi",
    "crx",
    "service",
    "socket",
    "timer",
];

/// Program names (basename, `*` wildcard at the end) that are never a Stream handler.
pub const LINUX_NEVER_PROGRAMS: &[&str] = &[
    "sh",
    "bash",
    "dash",
    "zsh",
    "fish",
    "ksh",
    "mksh",
    "csh",
    "tcsh",
    "busybox",
    "python*",
    "perl*",
    "ruby*",
    "node",
    "nodejs",
    "deno",
    "bun",
    "java",
    "javaws",
    "php*",
    "lua*",
    "tclsh*",
    "wish*",
    "mono",
    "dotnet",
    "wine*",
    "env",
    "xdg-open",
    "gio",
    "gnome-open",
    "kde-open*",
    "exo-open",
    "run-parts",
    "sudo",
    "pkexec",
    "su",
    "doas",
    "xterm",
    "uxterm",
    "gnome-terminal*",
    "kgx",
    "ptyxis",
    "konsole",
    "x-terminal-emulator",
    "xfce4-terminal",
    "tilix",
    "alacritty",
    "kitty",
    "foot",
    "wezterm*",
    "terminator",
    "dpkg",
    "apt",
    "apt-get",
    "gdebi*",
    "snap",
    "snap-store",
    "gnome-software",
    "plasma-discover",
    "rpm",
    "dnf",
    "systemctl",
    "systemd-run",
    "nautilus",
    "dolphin",
];

/// Browser markers (program basename or desktop id, lower case, substring).
const BROWSER_MARKERS: &[&str] = &[
    "firefox",
    "librewolf",
    "chromium",
    "chrome",
    "brave",
    "microsoft-edge",
    "msedge",
    "vivaldi",
    "opera",
    "epiphany",
    "org.gnome.epiphany",
    "falkon",
    "midori",
    "konqueror",
    "zen-browser",
];

/// Directories searched for an `Exec` program given without a path. Fixed: the host's own
/// `PATH` comes from whoever started it.
pub const SAFE_PATH: &[&str] = &[
    "/usr/local/bin",
    "/usr/bin",
    "/bin",
    "/var/lib/flatpak/exports/bin",
    "/snap/bin",
];

/// The XDG base directories this resolver reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XdgDirs {
    /// `$XDG_CONFIG_HOME` (default `$HOME/.config`).
    pub config_home: Option<PathBuf>,
    /// `$XDG_CONFIG_DIRS` (default `/etc/xdg`).
    pub config_dirs: Vec<PathBuf>,
    /// `$XDG_DATA_HOME` (default `$HOME/.local/share`).
    pub data_home: Option<PathBuf>,
    /// `$XDG_DATA_DIRS` (default `/usr/local/share:/usr/share`).
    pub data_dirs: Vec<PathBuf>,
    /// `$XDG_CURRENT_DESKTOP`, lower case, in order.
    pub desktops: Vec<String>,
    /// The user's own bin directory (`$HOME/.local/bin`), searched after [`SAFE_PATH`].
    pub user_bin: Option<PathBuf>,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn env_list(name: &str, default: &[&str]) -> Vec<PathBuf> {
    let v = std::env::var(name).unwrap_or_default();
    let list: Vec<PathBuf> = v
        .split(':')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect();
    if list.is_empty() {
        default.iter().map(PathBuf::from).collect()
    } else {
        list
    }
}

impl XdgDirs {
    /// From the environment, with the spec defaults.
    pub fn from_env() -> Self {
        let home = env_path("HOME");
        Self {
            config_home: env_path("XDG_CONFIG_HOME")
                .or_else(|| home.as_ref().map(|h| h.join(".config"))),
            config_dirs: env_list("XDG_CONFIG_DIRS", &["/etc/xdg"]),
            data_home: env_path("XDG_DATA_HOME")
                .or_else(|| home.as_ref().map(|h| h.join(".local/share"))),
            data_dirs: env_list("XDG_DATA_DIRS", &["/usr/local/share", "/usr/share"]),
            desktops: std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .split(':')
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .collect(),
            user_bin: home.map(|h| h.join(".local/bin")),
        }
    }

    fn data(&self) -> impl Iterator<Item = &PathBuf> {
        self.data_home.iter().chain(self.data_dirs.iter())
    }

    /// The `mimeapps.list` files in precedence order.
    pub fn mimeapps_files(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut add = |dir: &Path| {
            for d in &self.desktops {
                out.push(dir.join(format!("{d}-mimeapps.list")));
            }
            out.push(dir.join("mimeapps.list"));
        };
        for d in self.config_home.iter().chain(self.config_dirs.iter()) {
            add(d);
        }
        for d in self.data() {
            add(&d.join("applications"));
        }
        out
    }
}

// ------------------------------------------------------------------------------ mime globs

/// The MIME type of extension `ext` (lower case, no dot) from `mime/globs2` (then `mime/globs`)
/// in the data directories. Only simple `*.ext` globs are used; the highest weight wins, the first
/// directory wins a tie.
pub fn mime_for_extension(dirs: &XdgDirs, ext: &str) -> Option<String> {
    let mut best: Option<(u32, String)> = None;
    for d in dirs.data() {
        if let Ok(text) = std::fs::read_to_string(d.join("mime/globs2")) {
            if let Some((w, m)) = match_globs2(&text, ext)
                && best.as_ref().is_none_or(|(bw, _)| w > *bw)
            {
                best = Some((w, m));
            }
        } else if let Ok(text) = std::fs::read_to_string(d.join("mime/globs"))
            && let Some(m) = match_globs(&text, ext)
            && best.is_none()
        {
            best = Some((50, m));
        }
    }
    best.map(|(_, m)| m)
}

fn ext_glob_matches(glob: &str, ext: &str, case_sensitive: bool) -> bool {
    let Some(g) = glob.strip_prefix("*.") else {
        return false;
    };
    if g.contains(['*', '?', '[']) {
        return false;
    }
    if case_sensitive {
        g == ext
    } else {
        g.eq_ignore_ascii_case(ext)
    }
}

/// `weight:type:glob[:flags]` lines.
pub fn match_globs2(text: &str, ext: &str) -> Option<(u32, String)> {
    let mut best: Option<(u32, String)> = None;
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(4, ':');
        let (Some(w), Some(m), Some(g)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let cs = parts
            .next()
            .is_some_and(|f| f.split(',').any(|f| f == "cs"));
        let Ok(w) = w.parse::<u32>() else { continue };
        if ext_glob_matches(g, ext, cs) && best.as_ref().is_none_or(|(bw, _)| w > *bw) {
            best = Some((w, m.to_owned()));
        }
    }
    best
}

/// `type:glob` lines (old format).
pub fn match_globs(text: &str, ext: &str) -> Option<String> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(':'))
        .find(|(_, g)| ext_glob_matches(g, ext, false))
        .map(|(m, _)| m.to_owned())
}

// ------------------------------------------------------------------------------ key files

/// The `key=value` pairs of one `[group]` of a freedesktop key file (localised keys skipped,
/// values unescaped).
pub fn key_file_group(text: &str, group: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if let Some(g) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = g == group;
            continue;
        }
        if !inside {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        if k.contains('[') {
            continue;
        }
        out.push((k.to_owned(), unescape_value(v.trim_start())));
    }
    out
}

/// Key-file string escapes: `\s \n \t \r \\` (anything else keeps its backslash).
pub fn unescape_value(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn list(v: &str) -> Vec<String> {
    v.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The handler candidates for `mime`, in order (module documentation, step 2).
pub fn desktop_ids_for(dirs: &XdgDirs, mime: &str) -> Vec<String> {
    let mut defaults = Vec::new();
    let mut added = Vec::new();
    let mut removed = BTreeSet::new();
    for f in dirs.mimeapps_files() {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        for (group, target) in [
            ("Default Applications", &mut defaults),
            ("Added Associations", &mut added),
        ] {
            for (k, v) in key_file_group(&text, group) {
                if k == mime {
                    target.extend(list(&v));
                }
            }
        }
        for (k, v) in key_file_group(&text, "Removed Associations") {
            if k == mime {
                removed.extend(list(&v));
            }
        }
    }
    let mut cache = Vec::new();
    for d in dirs.data() {
        if let Ok(text) = std::fs::read_to_string(d.join("applications/mimeinfo.cache")) {
            for (k, v) in key_file_group(&text, "MIME Cache") {
                if k == mime {
                    cache.extend(list(&v));
                }
            }
        }
    }
    let mut out = defaults;
    out.extend(
        added
            .into_iter()
            .chain(cache)
            .filter(|id| !removed.contains(id)),
    );
    let mut seen = BTreeSet::new();
    out.retain(|id| seen.insert(id.clone()));
    out
}

/// A desktop id is a file name ending in `.desktop`, without path tricks.
pub fn valid_desktop_id(id: &str) -> bool {
    id.ends_with(".desktop")
        && id.len() > ".desktop".len()
        && !id.starts_with('.')
        && !id.contains(['/', '\\', '\0'])
        && id != "..desktop"
}

/// The `.desktop` file of `id` (`a-b.desktop` may also live at `applications/a/b.desktop`).
pub fn find_desktop_file(dirs: &XdgDirs, id: &str) -> Option<PathBuf> {
    if !valid_desktop_id(id) {
        return None;
    }
    for d in dirs.data() {
        let apps = d.join("applications");
        let direct = apps.join(id);
        if direct.is_file() {
            return Some(direct);
        }
        // Prefix directories: `kde-foo.desktop` -> `kde/foo.desktop`.
        let mut rel = PathBuf::new();
        let mut rest = id;
        while let Some((dir, tail)) = rest.split_once('-') {
            rel.push(dir);
            let p = apps.join(&rel).join(tail);
            if p.is_file() {
                return Some(p);
            }
            rest = tail;
        }
    }
    None
}

/// The parts of a `[Desktop Entry]` the resolver uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    /// `Type`.
    pub kind: String,
    /// `Name`.
    pub name: String,
    /// `Exec` (unescaped).
    pub exec: Option<String>,
    /// `Terminal=true`.
    pub terminal: bool,
    /// `Hidden=true` (deleted entry).
    pub hidden: bool,
    /// `MimeType`.
    pub mime_types: Vec<String>,
}

impl DesktopEntry {
    /// Parses the `[Desktop Entry]` group.
    pub fn parse(text: &str) -> Self {
        let mut e = DesktopEntry::default();
        for (k, v) in key_file_group(text, "Desktop Entry") {
            match k.as_str() {
                "Type" => e.kind = v,
                "Name" => e.name = v,
                "Exec" => e.exec = Some(v),
                "Terminal" => e.terminal = v == "true",
                "Hidden" => e.hidden = v == "true",
                "MimeType" => e.mime_types = list(&v),
                _ => {}
            }
        }
        e
    }
}

// ------------------------------------------------------------------------------ Exec

/// Why an `Exec` value cannot be run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExecError {
    /// Unbalanced quotes or a stray backslash.
    #[error("the Exec value is not quoted correctly")]
    Quoting,
    /// A field code other than the ones allowed, or inside a quoted argument.
    #[error("the Exec value has a field code Gander does not expand")]
    FieldCode,
    /// No program.
    #[error("the Exec value is empty")]
    Empty,
    /// The program could not be found (only absolute paths and the fixed search path count).
    #[error("the handler program was not found")]
    NotFound,
    /// The file path cannot be passed as one argument (not absolute, or not valid UTF-8, or it
    /// contains a line break or NUL).
    #[error("the file path cannot be passed as one argument")]
    UnsafeFile,
}

/// One token of an `Exec` line: its text and whether it was (partly) quoted.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    text: String,
    quoted: bool,
}

/// Splits an `Exec` value (after key-file unescaping) into arguments: spaces separate, `"..."`
/// groups, inside quotes `\"`, `` \` ``, `\$`, `\\` are escapes.
fn exec_tokens(exec: &str) -> Result<Vec<Token>, ExecError> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut in_token = false;
    let mut in_quotes = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' => in_quotes = false,
                '\\' => match chars.next() {
                    Some(e @ ('"' | '`' | '$' | '\\')) => cur.push(e),
                    _ => return Err(ExecError::Quoting),
                },
                // Reserved characters must be escaped inside quotes.
                '`' | '$' => return Err(ExecError::Quoting),
                _ => cur.push(c),
            }
            continue;
        }
        match c {
            ' ' | '\t' | '\n' => {
                if in_token {
                    out.push(Token {
                        text: std::mem::take(&mut cur),
                        quoted,
                    });
                    in_token = false;
                    quoted = false;
                }
            }
            '"' => {
                in_quotes = true;
                quoted = true;
                in_token = true;
            }
            // Shell metacharacters outside quotes make the line shell syntax, which is not run.
            '\\' | '`' | '$' | '\'' | '>' | '<' | '|' | '&' | ';' | '(' | ')' | '*' | '?' | '#'
            | '~' | '[' => return Err(ExecError::Quoting),
            _ => {
                cur.push(c);
                in_token = true;
            }
        }
    }
    if in_quotes {
        return Err(ExecError::Quoting);
    }
    if in_token {
        out.push(Token { text: cur, quoted });
    }
    Ok(out)
}

/// A command ready to start: no shell, the file as exactly one argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecCommand {
    /// The program (absolute).
    pub program: PathBuf,
    /// Arguments after the program.
    pub args: Vec<String>,
    /// Environment assignments of a leading `env VAR=value ...`.
    pub env: Vec<(String, String)>,
}

fn checked_file(file: &Path) -> Result<String, ExecError> {
    let s = file.to_str().ok_or(ExecError::UnsafeFile)?;
    if !file.is_absolute() || s.contains(['\0', '\n', '\r']) {
        return Err(ExecError::UnsafeFile);
    }
    Ok(s.to_owned())
}

/// Finds `name` (a bare program name) in [`SAFE_PATH`] then `user_bin`; absolute paths are
/// taken as they are. Returns the canonical path of a regular file with an execute bit.
pub fn resolve_program(name: &str, user_bin: Option<&Path>) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if name.starts_with('/') {
        vec![PathBuf::from(name)]
    } else if name.contains('/') || name.is_empty() {
        return None;
    } else {
        SAFE_PATH
            .iter()
            .map(PathBuf::from)
            .chain(user_bin.map(Path::to_path_buf))
            .map(|d| d.join(name))
            .collect()
    };
    candidates.into_iter().find_map(|p| {
        let c = std::fs::canonicalize(&p).ok()?;
        let m = std::fs::metadata(&c).ok()?;
        (m.is_file() && m.permissions().mode() & 0o111 != 0).then_some(c)
    })
}

/// Expands `exec` for `file` (ADR-0009 #10): `%f %F %u %U` become the file path (in place, so
/// `--open=%f` stays one argument; a local path is a valid `%u`); `%%` is a percent; `%i %c %k`
/// and the deprecated `%d %D %n %N %v %m` are removed; any other code, or a code inside a quoted
/// argument, refuses the line. Without a file code the file is appended as the last argument.
/// A leading `env VAR=value ...` is turned into environment assignments. `resolve` maps the
/// program token to an absolute path.
pub fn expand_exec(
    exec: &str,
    file: &Path,
    resolve: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<ExecCommand, ExecError> {
    let file = checked_file(file)?;
    let tokens = exec_tokens(exec)?;
    let mut args = Vec::new();
    let mut saw_file = false;
    for t in &tokens {
        if !t.text.contains('%') {
            args.push(t.text.clone());
            continue;
        }
        if t.quoted {
            return Err(ExecError::FieldCode);
        }
        let mut out = String::new();
        let mut keep = true;
        let mut chars = t.text.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('f' | 'F' | 'u' | 'U') => {
                    out.push_str(&file);
                    saw_file = true;
                }
                Some('%') => out.push('%'),
                Some('i' | 'c' | 'k' | 'd' | 'D' | 'n' | 'N' | 'v' | 'm') => {
                    // A code standing alone disappears with its argument.
                    if t.text.len() == 2 {
                        keep = false;
                    }
                }
                _ => return Err(ExecError::FieldCode),
            }
        }
        if keep {
            args.push(out);
        }
    }
    let mut it = args.into_iter();
    let mut program = it.next().ok_or(ExecError::Empty)?;
    let mut env = Vec::new();
    if program == "env" || program == "/usr/bin/env" || program == "/bin/env" {
        loop {
            let next = it.next().ok_or(ExecError::Empty)?;
            match next.split_once('=') {
                Some((k, v))
                    if !k.is_empty()
                        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
                {
                    env.push((k.to_owned(), v.to_owned()));
                }
                _ if next.starts_with('-') => return Err(ExecError::Quoting),
                _ => {
                    program = next;
                    break;
                }
            }
        }
    }
    let mut args: Vec<String> = it.collect();
    if program.contains(&file) {
        // The file itself as the program: never.
        return Err(ExecError::FieldCode);
    }
    if !saw_file {
        args.push(file);
    }
    let program = resolve(&program).ok_or(ExecError::NotFound)?;
    Ok(ExecCommand { program, args, env })
}

// ------------------------------------------------------------------------------ refusals

/// Why a file is never streamed on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusedFile {
    /// An extension on [`LINUX_REFUSED_EXTENSIONS`] or the policy's step-1 list.
    Extension,
    /// An ELF binary (by its magic number).
    Elf,
    /// A `#!` script.
    Shebang,
    /// The file has an execute bit.
    Executable,
    /// A Windows/DOS executable (`MZ` magic), which Wine-style handlers could run.
    WindowsExecutable,
}

/// Whether `ext` (any case, no dot) is refused on Linux.
pub fn is_refused_extension(ext: &str) -> bool {
    LINUX_REFUSED_EXTENSIONS
        .iter()
        .any(|e| e.eq_ignore_ascii_case(ext))
        || gander_core::policy::rules::is_hard_refused_extension(ext)
}

/// Checks a file before it is offered to a handler (module documentation). Reads at most four
/// bytes. A file that cannot be inspected is refused (as [`RefusedFile::Executable`]).
pub fn refused_file(path: &Path) -> Option<RefusedFile> {
    use std::io::Read as _;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if gander_core::policy::rules::final_extension(name).is_some_and(|e| is_refused_extension(&e)) {
        return Some(RefusedFile::Extension);
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Some(RefusedFile::Executable);
    };
    if !meta.is_file() {
        return Some(RefusedFile::Executable);
    }
    let mut head = [0u8; 4];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    if n >= 4 && head == *b"\x7fELF" {
        return Some(RefusedFile::Elf);
    }
    if n >= 2 && head[..2] == *b"#!" {
        return Some(RefusedFile::Shebang);
    }
    if n >= 2 && head[..2] == *b"MZ" {
        return Some(RefusedFile::WindowsExecutable);
    }
    if meta.permissions().mode() & 0o111 != 0 && stores_exec_bits(path) {
        return Some(RefusedFile::Executable);
    }
    None
}

/// Whether the filesystem holding `path` keeps real POSIX execute bits.
///
/// NTFS through ntfs-3g (`fuseblk`), the kernel ntfs3 driver, FAT and exFAT show every file with
/// a fixed mode (often 0755), so the execute bit says nothing there; the content checks above
/// (ELF, `#!`, `MZ`) and the extension list still apply. FUSE is treated as mode-less because
/// ntfs-3g is FUSE; other FUSE filesystems lose only this one extra signal. When the type cannot
/// be read the bit counts (fail closed).
fn stores_exec_bits(path: &Path) -> bool {
    const FUSE: i64 = 0x6573_5546;
    const NTFS3: i64 = 0x7366_746e;
    const NTFS_OLD: i64 = 0x5346_544e;
    const MSDOS: i64 = 0x4d44;
    const EXFAT: i64 = 0x2011_bab0;
    match rustix::fs::statfs(path) {
        Ok(st) => {
            #[allow(clippy::unnecessary_cast, clippy::cast_possible_wrap)]
            let t = st.f_type as i64;
            !matches!(t, FUSE | NTFS3 | NTFS_OLD | MSDOS | EXFAT)
        }
        Err(_) => true,
    }
}

fn glob_prefix_match(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(p) => name.starts_with(p),
        None => name == pattern,
    }
}

/// Whether the program basename is on [`LINUX_NEVER_PROGRAMS`].
pub fn is_never_program(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    LINUX_NEVER_PROGRAMS
        .iter()
        .any(|p| glob_prefix_match(p, &name))
}

/// Whether the desktop id, the program or the arguments name a web browser.
pub fn is_browser(desktop_id: &str, program: &Path, args: &[String]) -> bool {
    let id = desktop_id.to_ascii_lowercase();
    let prog = program
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let flatpak_app = if prog == "flatpak" {
        args.iter()
            .find(|a| !a.starts_with('-') && a.contains('.'))
            .map(|a| a.to_ascii_lowercase())
            .unwrap_or_default()
    } else {
        String::new()
    };
    BROWSER_MARKERS
        .iter()
        .any(|m| id.contains(m) || prog.contains(m) || flatpak_app.contains(m))
}

/// Why a desktop entry is not a Stream handler, `None` when it may be one.
pub fn refused_handler(
    entry: &DesktopEntry,
    desktop_id: &str,
    cmd: &ExecCommand,
) -> Option<&'static str> {
    if entry.terminal {
        return Some("terminal application");
    }
    let prog = cmd
        .program
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if is_never_program(prog) {
        return Some("never-listed program");
    }
    if is_browser(desktop_id, &cmd.program, &cmd.args) {
        return Some("web browser (no isolated launch on Linux)");
    }
    None
}

// ------------------------------------------------------------------------------ resolver

/// A resolved handler with what the launch needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopHandler {
    /// The desktop id.
    pub id: String,
    /// The canonical `.desktop` path.
    pub path: PathBuf,
    /// The parsed entry.
    pub entry: DesktopEntry,
}

/// A placeholder used only to check an `Exec` value before a real file is known.
const PROBE_FILE: &str = "/nonexistent/gander-probe.txt";

/// Loads and checks one desktop entry (module documentation).
pub fn load_handler(dirs: &XdgDirs, id: &str) -> Result<DesktopHandler, String> {
    let path = find_desktop_file(dirs, id).ok_or("desktop file not found")?;
    let path = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
    load_handler_at(dirs, id, &path)
}

fn load_handler_at(dirs: &XdgDirs, id: &str, path: &Path) -> Result<DesktopHandler, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let entry = DesktopEntry::parse(&text);
    if entry.kind != "Application" || entry.hidden {
        return Err("not an application".into());
    }
    let exec = entry.exec.as_deref().ok_or("no Exec")?;
    let cmd = expand_exec(exec, Path::new(PROBE_FILE), &|p| {
        resolve_program(p, dirs.user_bin.as_deref())
    })
    .map_err(|e| e.to_string())?;
    if let Some(why) = refused_handler(&entry, id, &cmd) {
        return Err(why.into());
    }
    Ok(DesktopHandler {
        id: id.to_owned(),
        path: path.to_path_buf(),
        entry,
    })
}

impl DesktopHandler {
    /// The policy's view.
    pub fn info(&self) -> HandlerInfo {
        HandlerInfo {
            exe: self.path.clone(),
            command: self.entry.exec.clone(),
            signature: Signature::Unsigned,
            app_user_model_id: None,
            package_family_name: Some(self.id.clone()),
        }
    }
}

/// The production [`AssociationResolver`] on Linux (module documentation).
#[derive(Debug, Clone, Default)]
pub struct LinuxAssociations {
    /// Fixed directories (tests); `None` reads the environment on every call.
    pub dirs: Option<XdgDirs>,
}

/// The name the host uses on Windows; the same resolver on Linux.
pub type WindowsAssociations = LinuxAssociations;

impl LinuxAssociations {
    fn dirs(&self) -> XdgDirs {
        self.dirs.clone().unwrap_or_else(XdgDirs::from_env)
    }

    /// The first acceptable handler for `ext`, with every candidate tried in order.
    pub fn handler_for(&self, ext: &str) -> Option<DesktopHandler> {
        let ext = ext.strip_prefix('.').unwrap_or(ext);
        if ext.is_empty() || ext.contains(['/', '\\', '\0']) || is_refused_extension(ext) {
            return None;
        }
        let dirs = self.dirs();
        let mime = mime_for_extension(&dirs, &ext.to_ascii_lowercase())?;
        desktop_ids_for(&dirs, &mime)
            .into_iter()
            .find_map(|id| match load_handler(&dirs, &id) {
                Ok(h) => Some(h),
                Err(why) => {
                    tracing::debug!(id = %id, why = %why, "handler candidate skipped");
                    None
                }
            })
    }

    /// The handler behind a catalogue entry's `exe`: a `.desktop` file, or a desktop id.
    pub fn handler_at(&self, exe: &Path) -> Result<DesktopHandler, String> {
        let dirs = self.dirs();
        let s = exe.to_str().ok_or("not UTF-8")?;
        if !s.contains('/') {
            return load_handler(&dirs, s);
        }
        if !exe.is_absolute() || exe.extension().and_then(|e| e.to_str()) != Some("desktop") {
            return Err("a Linux catalogue entry names a .desktop file".into());
        }
        let path = std::fs::canonicalize(exe).map_err(|e| e.to_string())?;
        let id = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("bad name")?
            .to_owned();
        load_handler_at(&dirs, &id, &path)
    }
}

impl AssociationResolver for LinuxAssociations {
    fn resolve(&self, ext: &str) -> Result<Option<HandlerInfo>, AssocError> {
        Ok(self.handler_for(ext).map(|h| h.info()))
    }

    fn inspect(&self, exe: &Path) -> Result<HandlerInfo, AssocError> {
        self.handler_at(exe).map(|h| h.info()).map_err(AssocError)
    }
}

/// Host facts for the policy. Linux has no `%SystemRoot%`; the root path makes the Windows
/// system-directory rule match nothing real, and the Linux never list is applied by the resolver.
pub fn policy_environment() -> PolicyEnvironment {
    PolicyEnvironment {
        system_root: PathBuf::from("/"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve_any(p: &str) -> Option<PathBuf> {
        Some(if p.starts_with('/') {
            PathBuf::from(p)
        } else {
            PathBuf::from("/usr/bin").join(p)
        })
    }

    fn file() -> &'static Path {
        Path::new("/home/u/Share/a b \"q\".pdf")
    }

    #[test]
    fn exec_field_codes_expand_to_one_argument() {
        let c = expand_exec("papers %U", file(), &resolve_any).unwrap();
        assert_eq!(c.program, PathBuf::from("/usr/bin/papers"));
        assert_eq!(c.args, vec![file().to_str().unwrap().to_owned()]);
        let c = expand_exec("app --open=%f --icon %i %c %k", file(), &resolve_any).unwrap();
        assert_eq!(
            c.args,
            vec![format!("--open={}", file().display()), "--icon".to_owned()]
        );
        let c = expand_exec("app", file(), &resolve_any).unwrap();
        assert_eq!(
            c.args,
            vec![file().to_str().unwrap().to_owned()],
            "appended"
        );
        let c = expand_exec("app 100%% %F", file(), &resolve_any).unwrap();
        assert_eq!(c.args[0], "100%");
        let c = expand_exec(
            "/usr/bin/flatpak run --branch=stable --file-forwarding org.gnome.Papers @@ %f @@",
            file(),
            &resolve_any,
        )
        .unwrap();
        assert_eq!(c.args.len(), 7);
        assert_eq!(c.args[5], file().to_str().unwrap());
    }

    #[test]
    fn exec_quoting_and_refusals() {
        let c = expand_exec(
            r#""/opt/My App/app" "--title=a \"b\"" %f"#,
            file(),
            &resolve_any,
        )
        .unwrap();
        assert_eq!(c.program, PathBuf::from("/opt/My App/app"));
        assert_eq!(c.args[0], "--title=a \"b\"");
        for bad in [
            "app \"%f\"",
            "sh -c 'x' %f",
            "app $HOME %f",
            "app `id`",
            "app %x",
            "app \"unterminated",
            "app ; rm %f",
            "app | x",
            "",
        ] {
            assert!(expand_exec(bad, file(), &resolve_any).is_err(), "{bad}");
        }
        assert_eq!(
            expand_exec("app %f", Path::new("relative.pdf"), &resolve_any),
            Err(ExecError::UnsafeFile)
        );
        assert_eq!(
            expand_exec("app %f", Path::new("/a/b\nc.pdf"), &resolve_any),
            Err(ExecError::UnsafeFile)
        );
        assert_eq!(
            expand_exec("%f", file(), &resolve_any),
            Err(ExecError::FieldCode),
            "the file must never be the program"
        );
        assert_eq!(
            expand_exec("app %f", file(), &|_| None),
            Err(ExecError::NotFound)
        );
    }

    #[test]
    fn exec_env_prefix_becomes_assignments() {
        let c = expand_exec(
            "env BAMF_DESKTOP_FILE_HINT=/x.desktop GDK_BACKEND=x11 /snap/bin/app %U",
            file(),
            &resolve_any,
        )
        .unwrap();
        assert_eq!(c.program, PathBuf::from("/snap/bin/app"));
        assert_eq!(c.env.len(), 2);
        assert!(expand_exec("env -i app %f", file(), &resolve_any).is_err());
    }

    #[test]
    fn key_file_values_are_unescaped() {
        assert_eq!(unescape_value(r"a\sb\\c\;d"), "a b\\c\\;d");
        let g = key_file_group(
            "[Desktop Entry]\nName=X\nName[fr]=Y\nExec=x\\s%f\n[Other]\nExec=no\n",
            "Desktop Entry",
        );
        assert_eq!(
            g,
            vec![("Name".into(), "X".into()), ("Exec".into(), "x %f".into())]
        );
    }

    #[test]
    fn globs2_prefers_weight_and_honours_case_flag() {
        let t =
            "# c\n50:text/plain:*.txt\n80:application/pdf:*.pdf\n90:x/y:*.PDF:cs\n60:a/b:*.pdf\n";
        assert_eq!(match_globs2(t, "pdf"), Some((80, "application/pdf".into())));
        assert_eq!(match_globs2(t, "PDF").map(|x| x.1), Some("x/y".into()));
        assert_eq!(match_globs2(t, "doc"), None);
        assert_eq!(match_globs("a/b:*.x\n", "X"), Some("a/b".into()));
    }

    #[test]
    fn refused_kinds() {
        for e in [
            "desktop",
            "AppImage",
            "deb",
            "rpm",
            "run",
            "sh",
            "flatpakref",
            "docm",
            "xlsm",
            "exe",
        ] {
            assert!(is_refused_extension(e), "{e}");
        }
        assert!(!is_refused_extension("pdf"));
        for p in [
            "bash",
            "python3.12",
            "gnome-terminal-server",
            "xdg-open",
            "pkexec",
            "env",
        ] {
            assert!(is_never_program(p), "{p}");
        }
        assert!(!is_never_program("papers"));
        assert!(is_browser(
            "firefox_firefox.desktop",
            Path::new("/snap/bin/firefox"),
            &[]
        ));
        assert!(is_browser(
            "x.desktop",
            Path::new("/usr/bin/flatpak"),
            &["run".into(), "org.chromium.Chromium".into()]
        ));
        assert!(!is_browser(
            "org.gnome.Papers.desktop",
            Path::new("/usr/bin/flatpak"),
            &["run".into(), "org.gnome.Papers".into()]
        ));
        assert!(valid_desktop_id("a.desktop"));
        for bad in ["../a.desktop", "a/b.desktop", ".desktop", "a.txt"] {
            assert!(!valid_desktop_id(bad), "{bad}");
        }
    }

    #[test]
    fn refused_file_checks_content_and_mode() {
        let dir = std::env::temp_dir().join(format!("gander-assoc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = |n: &str, b: &[u8], mode: u32| {
            let p = dir.join(n);
            std::fs::write(&p, b).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            p
        };
        assert_eq!(
            refused_file(&w("a.pdf", b"\x7fELF\x02", 0o644)),
            Some(RefusedFile::Elf)
        );
        assert_eq!(
            refused_file(&w("b.txt", b"#!/bin/sh\n", 0o644)),
            Some(RefusedFile::Shebang)
        );
        assert_eq!(
            refused_file(&w("c.txt", b"hello", 0o755)),
            Some(RefusedFile::Executable)
        );
        assert_eq!(
            refused_file(&w("d.desktop", b"[Desktop Entry]", 0o644)),
            Some(RefusedFile::Extension)
        );
        assert_eq!(
            refused_file(&w("e.AppImage", b"x", 0o644)),
            Some(RefusedFile::Extension)
        );
        assert_eq!(refused_file(&w("f.pdf", b"%PDF-1.7", 0o644)), None);
        assert_eq!(
            refused_file(&w("g.pdf", b"MZ\x90\x00", 0o644)),
            Some(RefusedFile::WindowsExecutable)
        );
        assert_eq!(
            refused_file(&dir.join("missing.pdf")),
            Some(RefusedFile::Executable)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exec_bits_count_only_where_the_filesystem_stores_them() {
        // /proc keeps real modes; an unreadable path fails closed.
        assert!(stores_exec_bits(Path::new("/proc")));
        assert!(stores_exec_bits(Path::new("/nonexistent/gander")));
        // On an ntfs-3g checkout (this repository on the owner's NTFS drive) every file shows
        // 0755: the bit must not count there, while the content checks still do.
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let fuse = rustix::fs::statfs(&here).is_ok_and(|s| s.f_type == 0x6573_5546);
        if fuse {
            assert!(!stores_exec_bits(&here));
            assert_eq!(refused_file(&here), None);
        } else {
            eprintln!("not on FUSE/NTFS here; the mode-less branch is checked by f_type only");
        }
    }

    /// A fixture XDG tree: globs, mimeapps (default, added, removed), desktop files.
    fn fixture() -> (PathBuf, XdgDirs) {
        let root = std::env::temp_dir().join(format!(
            "gander-xdg-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let cfg = root.join("config");
        let data = root.join("data");
        let sys = root.join("sys");
        for d in [
            &cfg,
            &data.join("applications"),
            &sys.join("applications/kde"),
            &sys.join("mime"),
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(
            sys.join("mime/globs2"),
            "50:application/pdf:*.pdf\n50:text/plain:*.txt\n50:text/html:*.html\n50:image/png:*.png\n",
        )
        .unwrap();
        std::fs::write(
            cfg.join("mimeapps.list"),
            "[Default Applications]\napplication/pdf=missing.desktop;viewer.desktop;\ntext/html=web.desktop\n\
             [Added Associations]\ntext/plain=term.desktop;editor.desktop;\n\
             [Removed Associations]\nimage/png=kde-paint.desktop;\n",
        )
        .unwrap();
        std::fs::write(
            cfg.join("gnome-mimeapps.list"),
            "[Default Applications]\ntext/plain=gnomeedit.desktop\n",
        )
        .unwrap();
        std::fs::write(
            sys.join("applications/mimeinfo.cache"),
            "[MIME Cache]\nimage/png=kde-paint.desktop;\n",
        )
        .unwrap();
        let app = |name: &str, exec: &str, extra: &str| {
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\n{extra}")
        };
        std::fs::write(
            sys.join("applications/viewer.desktop"),
            app("Viewer", "/bin/true %f", ""),
        )
        .unwrap();
        std::fs::write(
            sys.join("applications/web.desktop"),
            app("Web", "firefox %u", ""),
        )
        .unwrap();
        std::fs::write(
            sys.join("applications/term.desktop"),
            app("T", "/bin/true %f", "Terminal=true\n"),
        )
        .unwrap();
        std::fs::write(
            sys.join("applications/editor.desktop"),
            app("E", "/bin/true %F", ""),
        )
        .unwrap();
        std::fs::write(
            sys.join("applications/gnomeedit.desktop"),
            app("G", "/bin/sh -c x", ""),
        )
        .unwrap();
        std::fs::write(
            sys.join("applications/kde/paint.desktop"),
            app("P", "/bin/true %u", ""),
        )
        .unwrap();
        let dirs = XdgDirs {
            config_home: Some(cfg),
            config_dirs: vec![],
            data_home: Some(data),
            data_dirs: vec![sys],
            desktops: vec!["gnome".into()],
            user_bin: None,
        };
        (root, dirs)
    }

    #[test]
    fn mimeapps_resolution_follows_precedence_and_refusals() {
        let (root, dirs) = fixture();
        let r = LinuxAssociations {
            dirs: Some(dirs.clone()),
        };
        let pdf = r.resolve("pdf").unwrap().expect("viewer");
        assert_eq!(pdf.package_family_name.as_deref(), Some("viewer.desktop"));
        assert!(pdf.exe.ends_with("viewer.desktop"));
        assert_eq!(pdf.command.as_deref(), Some("/bin/true %f"));
        assert_eq!(pdf.signature, Signature::Unsigned);
        // gnome-mimeapps names a shell handler (refused); term is Terminal=true (refused);
        // editor is next.
        assert_eq!(
            r.resolve("txt")
                .unwrap()
                .and_then(|h| h.package_family_name),
            Some("editor.desktop".into())
        );
        assert!(r.resolve("html").unwrap().is_none(), "browser refused");
        assert!(r.resolve("png").unwrap().is_none(), "removed association");
        assert!(r.resolve("desktop").unwrap().is_none());
        assert!(r.resolve("unknown").unwrap().is_none());
        // kde-paint.desktop lives in a prefix directory.
        assert!(find_desktop_file(&dirs, "kde-paint.desktop").is_some());
        // A catalogue entry naming the desktop file.
        let i = r.inspect(&pdf.exe).unwrap();
        assert_eq!(i, pdf);
        assert!(r.inspect(Path::new("/bin/true")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
