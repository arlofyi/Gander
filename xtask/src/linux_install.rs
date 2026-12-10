// SPDX-License-Identifier: Apache-2.0
//! `cargo xtask install-linux` and `cargo xtask uninstall-linux` (ADR-0009 #14): the per-user
//! Linux install. No root, no system directories, no firewall or service changes.
//!
//! ```text
//! cargo xtask install-linux [--release] [--prefix <dir>] [--no-build] [--no-autostart]
//! cargo xtask uninstall-linux [--prefix <dir>]
//! ```
//!
//! With the default prefix `$HOME/.local` the install writes:
//!
//! | Path | What |
//! | --- | --- |
//! | `lib/gander/gander-host`, `lib/gander/gander-render` | the release binaries (`cargo build --locked --release`) |
//! | `lib/gander/install.json` | `{"kind": "linux-user", "version": "X.Y.Z"}`: marks the per-user install, so the host updates itself (ADR-0010) |
//! | `bin/gander` | a two-line `sh` launcher that `exec`s the host with its arguments |
//! | `share/applications/fyi.arlo.Gander.desktop` | the menu entry (`gander --open`) |
//! | `share/icons/hicolor/<n>x<n>/apps/fyi.arlo.Gander.png`, `scalable/apps/fyi.arlo.Gander.svg` | the app icon, rendered from `brand/` |
//! | `$XDG_CONFIG_HOME/autostart/gander.desktop` | sign-in start, written by the host's own `--autostart on` |
//!
//! Every file is written beside its target and renamed over it, so a running host keeps its old
//! binary until it restarts. Running the task again replaces everything (idempotent).
//! `update-desktop-database` and `gtk-update-icon-cache` run when present; their failures are
//! only reported. Uninstall turns the autostart off through the installed host, then removes
//! exactly the files above (and the `lib/gander` folder when it is empty). The user's
//! configuration, data and cache (`$XDG_CONFIG_HOME/gander`, `$XDG_DATA_HOME/gander`,
//! `$XDG_CACHE_HOME/gander`) are never touched.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context as _, Result, bail};

use crate::proc::{display_path, find_on_path, workspace_root};

/// The application id (also the icon name and the `.desktop` file name). Must match
/// `gander_host::ui::autostart::linux::APP_ID`.
pub const APP_ID: &str = "fyi.arlo.Gander";

/// The install marker (`gander_host::update::linux::INSTALL_JSON`).
pub const INSTALL_JSON: &str = "install.json";

/// `install.json` for `version` (`gander_host::update::linux::InstallMarker`).
pub fn install_marker(version: &str) -> String {
    format!("{{\n  \"kind\": \"linux-user\",\n  \"version\": \"{version}\"\n}}\n")
}

/// The binaries installed into `lib/gander`.
pub const BINARIES: [&str; 2] = ["gander-host", "gander-render"];

#[derive(Debug, PartialEq, Eq)]
struct Options {
    prefix: Option<PathBuf>,
    build: bool,
    autostart: bool,
}

fn parse(args: &[String], install: bool) -> Result<Options> {
    let mut o = Options {
        prefix: None,
        build: true,
        autostart: true,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--prefix" => {
                let p = it.next().context("--prefix needs a directory")?;
                o.prefix = Some(PathBuf::from(p));
            }
            // The install is always a release build; the flag is accepted for symmetry with
            // `build-host`.
            "--release" if install => {}
            "--no-build" if install => o.build = false,
            "--no-autostart" if install => o.autostart = false,
            other => bail!(
                "unknown option {other} (install-linux [--release] [--prefix <dir>] [--no-build] \
                 [--no-autostart] | uninstall-linux [--prefix <dir>])"
            ),
        }
    }
    Ok(o)
}

/// Where everything goes under one prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Layout {
    lib: PathBuf,
    launcher: PathBuf,
    desktop: PathBuf,
    icons: PathBuf,
}

impl Layout {
    fn new(prefix: &Path) -> Self {
        let share = prefix.join("share");
        Self {
            lib: prefix.join("lib").join("gander"),
            launcher: prefix.join("bin").join("gander"),
            desktop: share.join("applications").join(format!("{APP_ID}.desktop")),
            icons: share.join("icons").join("hicolor"),
        }
    }

    fn host(&self) -> PathBuf {
        self.lib.join("gander-host")
    }

    /// The per-user install marker the self-update reads.
    fn marker(&self) -> PathBuf {
        self.lib.join(INSTALL_JSON)
    }

    fn icon_png(&self, size: u32) -> PathBuf {
        self.icons
            .join(format!("{size}x{size}"))
            .join("apps")
            .join(format!("{APP_ID}.png"))
    }

    fn icon_svg(&self) -> PathBuf {
        self.icons
            .join("scalable")
            .join("apps")
            .join(format!("{APP_ID}.svg"))
    }

    /// Every file the install writes (not the autostart entry, which the host owns).
    fn files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = BINARIES.iter().map(|b| self.lib.join(b)).collect();
        v.push(self.marker());
        v.push(self.launcher.clone());
        v.push(self.desktop.clone());
        v.extend(
            crate::icons::HICOLOR_SIZES
                .iter()
                .map(|&s| self.icon_png(s)),
        );
        v.push(self.icon_svg());
        v
    }
}

fn default_prefix() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").context("HOME is not set; pass --prefix")?;
    let home = PathBuf::from(home);
    if !home.is_absolute() {
        bail!("HOME is not an absolute path; pass --prefix");
    }
    Ok(home.join(".local"))
}

fn absolute(prefix: PathBuf) -> Result<PathBuf> {
    if prefix.is_absolute() {
        Ok(prefix)
    } else {
        Ok(std::env::current_dir()?.join(prefix))
    }
}

/// Single-quotes `s` for `sh` (a `'` becomes `'\''`).
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The launcher script for the host at `host`.
fn launcher_script(host: &Path) -> Result<String> {
    let host = host.to_str().context("the install path is not UTF-8")?;
    Ok(format!(
        "#!/bin/sh\n# Gander launcher, written by `cargo xtask install-linux`.\nexec {} \"$@\"\n",
        sh_quote(host)
    ))
}

/// Quotes one `Exec` argument by the Desktop Entry rules (see
/// `gander_host::ui::autostart::linux::exec_quote`; the same rules, kept in step by a test there).
fn exec_quote(arg: &str) -> String {
    const RESERVED: &[char] = &[
        ' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(',
        ')', '`',
    ];
    let arg = arg.replace('%', "%%");
    let quoted = if arg.contains(RESERVED) || arg.is_empty() {
        let mut q = String::from('"');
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
    quoted.replace('\\', "\\\\")
}

/// The menu entry: opens the Gander window (starting the host if it is not running).
fn desktop_entry(launcher: &Path) -> Result<String> {
    let launcher = launcher.to_str().context("the install path is not UTF-8")?;
    if launcher.contains(['\n', '\r']) {
        bail!("the install path contains a line break");
    }
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Gander\n\
         GenericName=File access from your phone\n\
         Comment=Reach the files on this computer from your phone over your private network\n\
         Exec={} --open\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=Network;FileTransfer;\n\
         Keywords=phone;tablet;files;remote;share;tailscale;\n\
         StartupNotify=false\n\
         StartupWMClass={APP_ID}\n\
         SingleMainWindow=true\n",
        exec_quote(launcher)
    ))
}

/// Writes `bytes` to `path` through a temporary file in the same folder and a rename, with
/// `mode` on Unix. Returns whether the content changed.
fn install_file(path: &Path, bytes: &[u8], mode: u32) -> Result<bool> {
    let dir = path.parent().context("no parent folder")?;
    std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let same = std::fs::read(path).is_ok_and(|old| old == bytes);
    let name = path
        .file_name()
        .context("no file name")?
        .to_string_lossy()
        .into_owned();
    let tmp = dir.join(format!(".{name}.install-{}", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        std::fs::write(&tmp, bytes)?;
        set_mode(&tmp, mode)?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("write {}", path.display()));
    }
    Ok(!same)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

fn report(path: &Path, changed: bool) {
    println!(
        "  {} {}",
        if changed { "wrote    " } else { "unchanged" },
        display_path(path)
    );
}

/// Runs an optional cache tool; a missing tool or a failure is reported, never fatal.
fn refresh(tool: &str, args: &[&Path]) {
    let Some(exe) = find_on_path(tool) else {
        println!("  skipped   {tool} (not installed)");
        return;
    };
    match Command::new(exe).args(args).output() {
        Ok(out) if out.status.success() => println!("  ran       {tool}"),
        Ok(out) => println!(
            "  warning   {tool} failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => println!("  warning   {tool} could not run: {e}"),
    }
}

fn refuse_root() -> Result<()> {
    if let Ok(out) = crate::proc::capture("id", &["-u"])
        && out.first_line().trim() == "0"
    {
        bail!("refusing to run as root: Gander installs per user (ADR-0009 #14)");
    }
    Ok(())
}

pub fn build_release() -> Result<PathBuf> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut args = vec!["build", "--locked", "--release"];
    for p in BINARIES {
        args.extend(["-p", p]);
    }
    println!("cargo {}", args.join(" "));
    let status = Command::new(cargo)
        .current_dir(workspace_root())
        .args(&args)
        .status()
        .context("run cargo build")?;
    if !status.success() {
        bail!("cargo build failed");
    }
    Ok(crate::host::target_dir().join("release"))
}

/// `cargo xtask install-linux`.
pub fn run_install(args: &[String]) -> Result<ExitCode> {
    if !cfg!(target_os = "linux") {
        bail!(
            "install-linux installs the Linux host; on Windows use `cargo xtask installer-build`"
        );
    }
    let o = parse(args, true)?;
    refuse_root()?;
    let prefix = absolute(o.prefix.map_or_else(default_prefix, Ok)?)?;
    let layout = Layout::new(&prefix);
    let release = if o.build {
        build_release()?
    } else {
        crate::host::target_dir().join("release")
    };
    println!("installing Gander into {}", display_path(&prefix));
    for name in BINARIES {
        let src = release.join(name);
        let bytes = std::fs::read(&src).with_context(|| {
            format!(
                "read {} (build it first, or drop --no-build)",
                src.display()
            )
        })?;
        let dst = layout.lib.join(name);
        report(&dst, install_file(&dst, &bytes, 0o755)?);
    }
    let marker = install_marker(env!("CARGO_PKG_VERSION"));
    report(
        &layout.marker(),
        install_file(&layout.marker(), marker.as_bytes(), 0o644)?,
    );
    let script = launcher_script(&layout.host())?;
    report(
        &layout.launcher,
        install_file(&layout.launcher, script.as_bytes(), 0o755)?,
    );
    let entry = desktop_entry(&layout.launcher)?;
    report(
        &layout.desktop,
        install_file(&layout.desktop, entry.as_bytes(), 0o644)?,
    );
    let root = workspace_root();
    for (size, png) in crate::icons::hicolor_pngs(&root)? {
        let p = layout.icon_png(size);
        report(&p, install_file(&p, &png, 0o644)?);
    }
    let svg = std::fs::read(root.join("brand/gander-app-icon.svg"))
        .context("read brand/gander-app-icon.svg")?;
    report(
        &layout.icon_svg(),
        install_file(&layout.icon_svg(), &svg, 0o644)?,
    );
    let applications = layout.desktop.parent().unwrap_or(&prefix).to_path_buf();
    refresh("update-desktop-database", &[&applications]);
    refresh(
        "gtk-update-icon-cache",
        &[
            Path::new("-q"),
            Path::new("-t"),
            Path::new("-f"),
            &layout.icons,
        ],
    );
    if o.autostart {
        // The host writes its own entry, so the Settings switch and this task agree.
        let status = Command::new(layout.host())
            .args(["--autostart", "on"])
            .status()
            .context("run gander-host --autostart on")?;
        if !status.success() {
            bail!("gander-host --autostart on failed ({status})");
        }
    } else {
        println!("  skipped   autostart (--no-autostart)");
    }
    let on_path = std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p).any(|d| Some(d.as_path()) == layout.launcher.parent())
    });
    println!(
        "done. Start it from the app menu (Gander), or run {}{}",
        display_path(&layout.launcher),
        if on_path {
            String::new()
        } else {
            " (its folder is not on PATH in this shell)".to_owned()
        }
    );
    Ok(ExitCode::SUCCESS)
}

/// `cargo xtask uninstall-linux`.
pub fn run_uninstall(args: &[String]) -> Result<ExitCode> {
    if !cfg!(target_os = "linux") {
        bail!("uninstall-linux removes the Linux host; on Windows uninstall the MSI");
    }
    let o = parse(args, false)?;
    refuse_root()?;
    let prefix = absolute(o.prefix.map_or_else(default_prefix, Ok)?)?;
    let layout = Layout::new(&prefix);
    println!("removing Gander from {}", display_path(&prefix));
    if layout.host().is_file() {
        match Command::new(layout.host())
            .args(["--autostart", "off"])
            .status()
        {
            Ok(s) if s.success() => {}
            Ok(s) => println!("  warning   gander-host --autostart off failed ({s})"),
            Err(e) => println!("  warning   gander-host --autostart off could not run: {e}"),
        }
    }
    let mut removed = 0;
    // Leftovers of a self-update that did not finish cleaning up.
    let leftovers = BINARIES.iter().map(|b| layout.lib.join(format!("{b}.old")));
    for f in layout.files().into_iter().chain(leftovers) {
        match std::fs::remove_file(&f) {
            Ok(()) => {
                removed += 1;
                println!("  removed   {}", display_path(&f));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => bail!("remove {}: {e}", f.display()),
        }
    }
    // Only an empty folder goes; anything else in it is not ours.
    if std::fs::remove_dir(&layout.lib).is_ok() {
        println!("  removed   {}", display_path(&layout.lib));
    }
    let applications = layout.desktop.parent().unwrap_or(&prefix).to_path_buf();
    if applications.is_dir() {
        refresh("update-desktop-database", &[&applications]);
    }
    if layout.icons.is_dir() {
        refresh(
            "gtk-update-icon-cache",
            &[
                Path::new("-q"),
                Path::new("-t"),
                Path::new("-f"),
                &layout.icons,
            ],
        );
    }
    println!(
        "done ({removed} file(s) removed). Configuration and data under $XDG_CONFIG_HOME/gander \
         and $XDG_DATA_HOME/gander are kept."
    );
    Ok(ExitCode::SUCCESS)
}

/// `test-all`'s Linux packaging step: the menu entry validates with `desktop-file-validate`
/// (when installed) and the hicolor icons render. Writes only to a temporary folder.
pub fn check_packaging() -> Result<Option<&'static str>> {
    let root = workspace_root();
    let pngs = crate::icons::hicolor_pngs(&root)?;
    if pngs.len() != crate::icons::HICOLOR_SIZES.len() {
        bail!("not every hicolor size rendered");
    }
    let Some(validate) = find_on_path("desktop-file-validate") else {
        return Ok(Some("desktop-file-validate not installed"));
    };
    let dir = std::env::temp_dir().join(format!("gander-desktop-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{APP_ID}.desktop"));
    std::fs::write(
        &file,
        desktop_entry(Path::new("/home/user name/.local/bin/gander"))?,
    )?;
    let out = Command::new(validate).arg(&file).output();
    let _ = std::fs::remove_dir_all(&dir);
    let out = out.context("run desktop-file-validate")?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() || text.contains("error:") {
        bail!("desktop-file-validate: {}", text.trim());
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn options_parse() {
        let o = parse(
            &args(&["--release", "--prefix", "/p", "--no-autostart"]),
            true,
        )
        .unwrap();
        assert_eq!(o.prefix, Some(PathBuf::from("/p")));
        assert!(o.build && !o.autostart);
        assert!(!parse(&args(&["--no-build"]), true).unwrap().build);
        assert!(parse(&args(&["--no-build"]), false).is_err());
        assert!(parse(&args(&["--prefix"]), true).is_err());
        assert!(parse(&args(&["--bogus"]), true).is_err());
    }

    #[test]
    fn the_layout_is_the_xdg_one() {
        let l = Layout::new(Path::new("/home/u/.local"));
        assert_eq!(
            l.host(),
            PathBuf::from("/home/u/.local/lib/gander/gander-host")
        );
        assert_eq!(l.launcher, PathBuf::from("/home/u/.local/bin/gander"));
        assert_eq!(
            l.desktop,
            PathBuf::from("/home/u/.local/share/applications/fyi.arlo.Gander.desktop")
        );
        assert_eq!(
            l.icon_png(48),
            PathBuf::from("/home/u/.local/share/icons/hicolor/48x48/apps/fyi.arlo.Gander.png")
        );
        let files = l.files();
        assert_eq!(
            files.len(),
            2 + 1 + 1 + 1 + crate::icons::HICOLOR_SIZES.len() + 1
        );
        assert!(files.iter().all(|f| f.starts_with("/home/u/.local")));
    }

    #[test]
    fn the_launcher_execs_the_host_with_its_arguments() {
        let s = launcher_script(Path::new("/opt/it's here/lib/gander/gander-host")).unwrap();
        assert!(s.starts_with("#!/bin/sh\n"));
        assert!(s.contains("exec '/opt/it'\\''s here/lib/gander/gander-host' \"$@\"\n"));
    }

    #[test]
    fn the_menu_entry_opens_the_window_and_quotes_the_path() {
        let e = desktop_entry(Path::new("/home/a b/.local/bin/gander")).unwrap();
        assert!(
            e.contains("\nExec=\"/home/a b/.local/bin/gander\" --open\n"),
            "{e}"
        );
        assert!(e.contains(&format!("\nIcon={APP_ID}\n")));
        assert!(e.contains("\nType=Application\n"));
        assert_eq!(exec_quote("/a/100%"), "/a/100%%");
        assert_eq!(exec_quote("/a/$x\\y"), "\"/a/\\\\$x\\\\\\\\y\"");
        assert!(desktop_entry(Path::new("/a\nb")).is_err());
    }

    #[test]
    fn files_are_replaced_by_rename_and_report_changes() {
        let dir = std::env::temp_dir().join(format!(
            "gander-install-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let f = dir.join("a").join("b.txt");
        assert!(install_file(&f, b"one", 0o644).unwrap());
        assert!(
            !install_file(&f, b"one", 0o644).unwrap(),
            "same bytes: unchanged"
        );
        assert!(install_file(&f, b"two", 0o755).unwrap());
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&f).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
        assert_eq!(std::fs::read_dir(f.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_install_marker_is_what_the_host_reads() {
        let m: serde_json::Value = serde_json::from_str(&install_marker("0.2.0")).unwrap();
        assert_eq!(m["kind"], "linux-user");
        assert_eq!(m["version"], "0.2.0");
        let host =
            std::fs::read_to_string(workspace_root().join("host/gander-host/src/update/linux.rs"))
                .unwrap();
        assert!(host.contains(&format!(
            "pub const INSTALL_JSON: &str = \"{INSTALL_JSON}\";"
        )));
        assert!(host.contains("pub const KIND_LINUX_USER: &str = \"linux-user\";"));
    }

    #[test]
    fn the_app_id_matches_the_host() {
        let host = std::fs::read_to_string(
            workspace_root().join("host/gander-host/src/ui/autostart/linux.rs"),
        )
        .unwrap();
        assert!(host.contains(&format!("pub const APP_ID: &str = \"{APP_ID}\";")));
    }
}
