// SPDX-License-Identifier: Apache-2.0
//! "Start Gander when I sign in" on Linux (ADR-0009 #14): a freedesktop autostart entry,
//! `$XDG_CONFIG_HOME/autostart/gander.desktop` (default `~/.config/autostart`), that the desktop
//! session (GNOME, KDE, XFCE...) starts at sign-in as the signed-in user. No root, no system
//! service, nothing that runs with more rights than the owner.
//!
//! The entry's `Exec` is the installed launcher (`<prefix>/bin/gander`, written by
//! `cargo xtask install-linux`) when the running host sits in `<prefix>/lib/gander/`, else the
//! running executable itself. The value is quoted by the Desktop Entry rules, so a path with
//! spaces or quotes stays one argument and nothing in it is expanded.
//!
//! Turning the switch off removes the file. An entry the owner disabled by hand (`Hidden=true` or
//! `X-GNOME-Autostart-enabled=false`) reads as off; an entry that starts another copy is reported
//! under the switch, like the Windows task.

use std::path::{Path, PathBuf};

use super::Autostart;
use crate::ui::controller::{AutostartView, ControlError, ControlResult};

/// The file name of the autostart entry.
pub const FILE_NAME: &str = "gander.desktop";

/// The application id (reverse DNS of the project's domain; it names no person). The installed
/// `.desktop` file is `<APP_ID>.desktop` and the icon theme name is the same.
pub const APP_ID: &str = "fyi.arlo.Gander";

/// `$XDG_CONFIG_HOME/autostart`, or `$HOME/.config/autostart`. `None` without either.
pub fn autostart_dir() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".config"))
        })?;
    Some(config.join("autostart"))
}

/// The command the entry starts for the host executable `exe`: the launcher
/// `<prefix>/bin/gander` when `exe` is `<prefix>/lib/gander/<name>` and the launcher exists.
pub fn launcher_for(exe: &Path) -> PathBuf {
    let launcher = exe
        .parent()
        .filter(|dir| dir.file_name().is_some_and(|n| n == "gander"))
        .and_then(Path::parent)
        .filter(|lib| lib.file_name().is_some_and(|n| n == "lib"))
        .and_then(Path::parent)
        .map(|prefix| prefix.join("bin").join("gander"));
    match launcher {
        Some(l) if l.is_file() => l,
        _ => exe.to_path_buf(),
    }
}

/// Quotes one argument for a Desktop Entry `Exec` key (spec 1.5, "The Exec key"), then escapes the
/// result as a string value (a backslash becomes two). Arguments without reserved characters are
/// left bare. `%` is doubled so it is never read as a field code.
pub fn exec_quote(arg: &str) -> String {
    const RESERVED: &[char] = &[
        ' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(',
        ')', '`',
    ];
    let arg = arg.replace('%', "%%");
    let quoted = if arg.contains(RESERVED) || arg.is_empty() {
        let mut q = String::with_capacity(arg.len() + 2);
        q.push('"');
        for c in arg.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                q.push('\\');
            }
            q.push(c);
        }
        q.push('"');
        q
    } else {
        arg
    };
    // String-value escaping comes last: the reader undoes it first.
    quoted.replace('\\', "\\\\")
}

/// Undoes [`exec_quote`] for the first argument of an `Exec` value (enough to compare it).
pub fn exec_program(exec: &str) -> Option<String> {
    let value = unescape_string(exec.trim());
    let mut chars = value.chars().peekable();
    let mut out = String::new();
    if chars.peek() == Some(&'"') {
        chars.next();
        while let Some(c) = chars.next() {
            match c {
                '\\' => out.push(chars.next()?),
                '"' => break,
                c => out.push(c),
            }
        }
    } else {
        out.extend(chars.take_while(|c| !c.is_whitespace()));
    }
    let out = out.replace("%%", "%");
    (!out.is_empty()).then_some(out)
}

fn unescape_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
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
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// The autostart entry for `exec` (already the launcher or executable path).
pub fn render_entry(exec: &Path) -> Result<String, String> {
    if !exec.is_absolute() {
        return Err(format!(
            "the executable path is not absolute: {}",
            exec.display()
        ));
    }
    let exec = exec
        .to_str()
        .ok_or_else(|| format!("the executable path is not UTF-8: {}", exec.display()))?;
    if exec.contains(['\n', '\r']) {
        return Err("the executable path contains a line break".to_owned());
    }
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Gander\n\
         Comment=Reach the files on this computer from your phone\n\
         Exec={}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        exec_quote(exec)
    ))
}

/// What an autostart entry says, as far as the switch cares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryFacts {
    /// Not `Hidden=true` and not `X-GNOME-Autostart-enabled=false`.
    pub enabled: bool,
    /// The program `Exec` starts.
    pub program: Option<String>,
}

/// Reads the `[Desktop Entry]` group of `text`.
pub fn inspect_entry(text: &str) -> EntryFacts {
    let mut in_group = false;
    let mut hidden = false;
    let mut gnome_off = false;
    let mut program = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_group || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            "X-GNOME-Autostart-enabled" => gnome_off = value.eq_ignore_ascii_case("false"),
            "Exec" => program = exec_program(value),
            _ => {}
        }
    }
    EntryFacts {
        enabled: !hidden && !gnome_off,
        program,
    }
}

/// The autostart entry behind the Settings switch on Linux.
#[derive(Debug)]
pub struct DesktopAutostart {
    file: PathBuf,
    exec: PathBuf,
}

impl DesktopAutostart {
    /// An autostart that writes `dir/gander.desktop` starting `exec`.
    pub fn new(dir: impl AsRef<Path>, exec: impl Into<PathBuf>) -> Self {
        Self {
            file: dir.as_ref().join(FILE_NAME),
            exec: exec.into(),
        }
    }

    /// The real thing: the user's autostart folder and the launcher of the running executable.
    pub fn for_current_exe() -> Result<Self, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("cannot find the gander-host executable: {e}"))?;
        let dir =
            autostart_dir().ok_or_else(|| "neither XDG_CONFIG_HOME nor HOME is set".to_owned())?;
        Ok(Self::new(dir, launcher_for(&exe)))
    }

    /// The entry file this autostart manages.
    pub fn file(&self) -> &Path {
        &self.file
    }

    fn write(&self) -> Result<(), String> {
        use std::io::Write as _;
        let text = render_entry(&self.exec)?;
        let dir = self
            .file
            .parent()
            .ok_or_else(|| "the autostart folder has no parent".to_owned())?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // Written beside and renamed over, so a session starting meanwhile never reads half a file.
        let tmp = dir.join(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
        let result = std::fs::File::create(&tmp)
            .and_then(|mut f| {
                f.write_all(text.as_bytes())?;
                f.sync_all()
            })
            .and_then(|()| std::fs::rename(&tmp, &self.file));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result.map_err(|e| format!("{}: {e}", self.file.display()))
    }
}

impl Autostart for DesktopAutostart {
    fn status(&self) -> AutostartView {
        let text = match std::fs::read_to_string(&self.file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return AutostartView {
                    enabled: false,
                    note: None,
                };
            }
            Err(e) => {
                return AutostartView {
                    enabled: false,
                    note: Some(format!("Could not read {}: {e}", self.file.display())),
                };
            }
        };
        let facts = inspect_entry(&text);
        let mut note = None;
        if let Some(program) = &facts.program
            && Path::new(program) != self.exec
        {
            note = Some(format!(
                "The sign-in entry starts {program}, not this copy. Turn the switch off and on to \
                 point it here."
            ));
        }
        if facts.program.is_none() {
            note = Some("The sign-in entry has no command.".to_owned());
        }
        AutostartView {
            enabled: facts.enabled && facts.program.is_some(),
            note,
        }
    }

    fn set_enabled(&self, enabled: bool) -> ControlResult<()> {
        let result = if enabled {
            self.write()
        } else {
            match std::fs::remove_file(&self.file) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("{}: {e}", self.file.display())),
            }
        };
        result.map_err(|e| {
            let what = if enabled { "turn on" } else { "turn off" };
            ControlError::new(format!("Could not {what} starting at sign-in: {e}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "gander-autostart-{tag}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn exec_values_are_quoted_only_when_needed_and_read_back() {
        assert_eq!(exec_quote("/usr/bin/gander"), "/usr/bin/gander");
        for path in [
            "/home/a b/.local/bin/gander",
            "/x/\"quoted\"/$HOME/`id`/back\\slash/100%",
            "/x/semi;colon & pipe|",
        ] {
            let q = exec_quote(path);
            assert!(q.starts_with('"'), "{q}");
            assert_eq!(exec_program(&q).as_deref(), Some(path), "{q}");
        }
        assert_eq!(exec_quote("/a/100%"), "/a/100%%");
        assert_eq!(
            exec_program("/usr/bin/gander --open").as_deref(),
            Some("/usr/bin/gander")
        );
    }

    #[test]
    fn the_entry_is_an_application_that_gnome_starts() {
        let text = render_entry(Path::new("/home/a b/.local/bin/gander")).unwrap();
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("\nType=Application\n"));
        assert!(text.contains("\nX-GNOME-Autostart-enabled=true\n"));
        assert!(text.contains(&format!("\nIcon={APP_ID}\n")));
        let facts = inspect_entry(&text);
        assert!(facts.enabled);
        assert_eq!(
            facts.program.as_deref(),
            Some("/home/a b/.local/bin/gander")
        );
        assert!(render_entry(Path::new("relative/gander")).is_err());
        assert!(render_entry(Path::new("/a\nExec=/bin/sh")).is_err());
    }

    #[test]
    fn an_entry_disabled_by_hand_reads_as_off() {
        let on = "[Desktop Entry]\nExec=/a/gander\n";
        assert!(inspect_entry(on).enabled);
        assert!(!inspect_entry("[Desktop Entry]\nExec=/a/gander\nHidden=true\n").enabled);
        assert!(
            !inspect_entry("[Desktop Entry]\nExec=/a/gander\nX-GNOME-Autostart-enabled=false\n")
                .enabled
        );
        // Keys of other groups do not count.
        let other = "[Desktop Entry]\nExec=/a/gander\n[Desktop Action x]\nHidden=true\n";
        assert!(inspect_entry(other).enabled);
    }

    #[test]
    fn turning_it_on_writes_the_entry_and_off_removes_it() {
        let s = Scratch::new("toggle");
        let dir = s.0.join("autostart");
        let a = DesktopAutostart::new(&dir, "/opt/x y/bin/gander");
        assert!(!a.status().enabled);
        a.set_enabled(true).unwrap();
        a.set_enabled(true).unwrap(); // idempotent
        let view = a.status();
        assert!(view.enabled, "{view:?}");
        assert_eq!(view.note, None);
        assert!(a.file().is_file());
        let leftovers: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no temporary file left behind");
        a.set_enabled(false).unwrap();
        a.set_enabled(false).unwrap();
        assert!(!a.file().exists());
        assert!(!a.status().enabled);
    }

    #[test]
    fn an_entry_for_another_copy_is_reported() {
        let s = Scratch::new("other");
        let a = DesktopAutostart::new(&s.0, "/home/a/.local/bin/gander");
        std::fs::write(a.file(), "[Desktop Entry]\nExec=/somewhere/else/gander\n").unwrap();
        let view = a.status();
        assert!(view.enabled);
        assert!(view.note.unwrap().contains("/somewhere/else/gander"));
    }

    #[test]
    fn the_launcher_is_used_when_the_host_is_installed() {
        let s = Scratch::new("launcher");
        let lib = s.0.join("lib").join("gander");
        let bin = s.0.join("bin");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let exe = lib.join("gander-host");
        // No launcher yet: the executable itself.
        assert_eq!(launcher_for(&exe), exe);
        std::fs::write(bin.join("gander"), "#!/bin/sh\n").unwrap();
        assert_eq!(launcher_for(&exe), bin.join("gander"));
        // A development build is not "installed".
        let dev = s.0.join("target").join("debug").join("gander-host");
        assert_eq!(launcher_for(&dev), dev);
    }
}
