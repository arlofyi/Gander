// SPDX-License-Identifier: Apache-2.0
//! The Windows install step: the verified MSI is handed to `msiexec /i <msi> /passive
//! /norestart` and the host exits. The MSI's major upgrade replaces the files and starts the
//! host again at the end (`installer/main.wxs`). Human-gated: needs a Windows run.

use std::path::{Path, PathBuf};

/// The per-user MSI install folder, `%LOCALAPPDATA%\Programs\Gander` (`installer/main.wxs`
/// `APPLICATIONFOLDER`), if `exe` runs from it.
pub fn msi_install_dir_of(exe: &Path) -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let expected = PathBuf::from(local).join("Programs").join("Gander");
    let dir = exe.parent()?;
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('/', "\\");
        s.strip_prefix(r"\\?\")
            .unwrap_or(&s)
            .trim_end_matches('\\')
            .to_lowercase()
    };
    (norm(dir) == norm(&expected)).then(|| dir.to_path_buf())
}

/// Starts `msiexec /i <msi> /passive /norestart`, detached, and returns at once.
pub fn launch_msi(msi: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt as _;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let msiexec = PathBuf::from(system).join("System32").join("msiexec.exe");
    std::process::Command::new(msiexec)
        .arg("/i")
        .arg(msi)
        .args(["/passive", "/norestart"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(drop)
}
