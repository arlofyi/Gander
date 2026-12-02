# 0009. Linux host

- Status: Accepted by default (2026-12-02, owner asked for "all features fully functional on Linux";
  every choice below may still be overridden in `docs/context.md`)
- Date: 2026-12-02

## Context

The owner now works on Ubuntu 26.04 (GNOME Shell 50, Wayland, PipeWire 1.6, kernel 7.0) and asked
for every Gander feature on Linux, then for it to be installed. Until now the host was Windows
only: `gander-win` (path resolver, config store, network, session, watcher, thumbnails, previews,
render worker, launch, input, clipboard, search) and `gander-stream::win` (WGC, Media Foundation,
WASAPI) had no Linux code, and `gander-host` built a hello-only server off Windows.

Measured on this machine (2026-12-02):

- `org.gnome.Shell.Introspect.GetWindows` answers `AccessDenied`; the private
  `org.gnome.Mutter.ScreenCast` / `RemoteDesktop` objects expose no interface to other clients.
  The only way for an ordinary app to capture a window and inject input on GNOME Wayland is the
  xdg-desktop-portal `ScreenCast` (v5, source types monitor|window|virtual) and `RemoteDesktop`
  (v2, keyboard|pointer|touchscreen) interfaces. Both show a GNOME dialog on the computer.
- No FFmpeg, no PipeWire/GStreamer/libopus development headers, no sudo for the session. GStreamer
  1.28 runtime is installed with `pipewiresrc` (gstreamer1.0-pipewire), `x264enc`
  (plugins-ugly), `videoconvert`/`videoscale` (base) and `gst-launch-1.0` (tools).
- `pdftoppm` (poppler-utils), `soffice` (LibreOffice), `gio`, `gdbus`, GTK 3 and
  libayatana-appindicator3 (with headers) are present. Tailscale runs (`tailscale0`).

## Decision (defaults)

1. **Platform crate.** `gander-win` stays the host's platform crate and gains
   `#[cfg(target_os = "linux")]` implementations with the same public API, so `gander-host`,
   `gander-stream` and `gander-render` change only their `cfg` gates. The crate rename
   (`gander-platform`) is deferred: it would touch every Windows path without a Windows build here.
   Windows behaviour must not change; `cargo check --target x86_64-pc-windows-msvc` is run from
   Linux as a guard (stub C toolchain, type-check only).
2. **Config and secrets.** `$XDG_CONFIG_HOME/gander` (0700) and owner-only files (0600, written
   via temp file + rename, opened with `O_NOFOLLOW`). There is no DPAPI equivalent that works
   without an unlocked keyring prompt; the identity key is protected by file permissions only,
   like an SSH key. Data and cache under `$XDG_DATA_HOME/gander` and `$XDG_CACHE_HOME/gander`.
3. **Path resolution.** Per-segment `openat2(RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS |
   RESOLVE_NO_MAGICLINKS | RESOLVE_NO_XDEV)` from an `O_PATH` root handle, `..` refused before
   any syscall; symlinks denied (same policy as Windows reparse points). Linux filesystems are
   compared case-sensitively (case-insensitive only when the directory reports casefolding).
   No ADS or 8.3 rules apply.
4. **Network.** Interfaces from `getifaddrs`, changes from a netlink route socket plus the 30 s
   poll; Tailscale WhoIs through the LocalAPI unix socket (`/run/tailscale/tailscaled.sock`,
   then `/var/run/...`), CLI fallback. No firewall changes (they need root); the self-check
   reports `ufw`/`nftables` state it can read.
5. **Session state.** Locked: `org.gnome.ScreenSaver.GetActive` and logind `LockedHint`; idle:
   `org.gnome.Mutter.IdleMonitor`; power: UPower; keep-awake: logind `Inhibit("idle:sleep")`.
   Unknown state fails closed for Stream, as on Windows.
6. **Stream capture.** One portal `RemoteDesktop` session with `ScreenCast.SelectSources(window)`:
   the owner picks the app window in the GNOME dialog on the computer (Stream on Linux is
   attended, as the roadmap said). PipeWire frames are encoded by a `gst-launch-1.0` child
   (`pipewiresrc fd=3 path=<node>` -> `videoconvert` -> `x264enc tune=zerolatency` (or a VA-API
   encoder when present) -> Annex B on stdout) and fed to the existing webrtc-rs track. No new C
   library is linked into the host.
7. **Input.** Portal `RemoteDesktop.NotifyPointerMotionAbsolute` (stream coordinates),
   `NotifyPointerButton`, `NotifyPointerAxis`, `NotifyKeyboardKeysym`, gated by the same lock and
   local-activity rules. Wayland has no reliable foreground query; the gate is the lock state, the
   local idle time and the portal session itself (input only reaches the shared session).
8. **Sound.** The PipeWire output streams of the launched process tree (`application.process.id`
   from `pw-dump`), captured by a GStreamer child as 48 kHz S16 and encoded with the existing
   libopus path. Never the system mix; no fallback.
9. **Clipboard.** Portal `Clipboard` on the same RemoteDesktop session, text only, same limits.
10. **Launch and associations.** freedesktop `.desktop` files and `mimeapps.list`, resolved without
    running anything; `Exec` expanded with only `%f %F %u %U` and the file path as one argument;
    no shell. Executables, scripts, `.desktop`, AppImage, `.deb`/`.rpm`/`.run`/`.sh` and
    macro-enabled documents are refused as on Windows.
11. **Render worker.** Same `gander-render` process per job, limited with `setrlimit` (address
    space, CPU, files), `PR_SET_NO_NEW_PRIVS`, `PR_SET_PDEATHSIG` and its own process group.
    Images through the `image` crate, PDF through `pdftoppm`, Office through LibreOffice headless,
    video posters through GStreamer; the Windows shell-thumbnail step has no Linux equivalent.
12. **Search.** No index service is required: a bounded walk of the share (same limits as the
    Windows fallback).
13. **UI.** egui/eframe on Wayland, tray through `tray-icon` (AppIndicator; Ubuntu enables the
    extension), file dialogs through `rfd` (portal), notifications through
    `org.freedesktop.Notifications`. Single instance: `flock` on a lock file in
    `$XDG_RUNTIME_DIR` plus a unix socket for `--open`.
14. **Install.** Per user, no sudo: `cargo xtask install-linux` puts the binaries in
    `~/.local/lib/gander`, a launcher in `~/.local/bin`, the `.desktop` file and icons in
    `~/.local/share`, and autostart in `~/.config/autostart`. `uninstall-linux` reverses it.

## Consequences

- Stream on Linux needs someone at the computer to approve the GNOME share dialog for each
  session (a restore token is kept where GNOME allows). That is stricter than Windows, not looser.
- Without DPAPI, a copied identity key file works on another machine; documented in
  `docs/security.md` as a Linux residual risk (owner to approve the text).
- The Linux code must be built and tested on Linux in CI (`ubuntu-latest` job), per CLAUDE.md.
