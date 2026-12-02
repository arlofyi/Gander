# Linux host port -- morning report (2026-12-03)

Branch `feat/linux-host` (not pushed, not merged to `main`). Decisions: ADR-0009 (Accepted by default).
`docs/context.md` was NOT updated: `main` has the owner's uncommitted editions edits to it; fold this
report into it when those are committed.

## Result

- The full host builds, lints and tests on Linux: `cargo clippy --workspace --all-targets -- -D warnings`
  clean, `cargo test --workspace` 1055 passed / 0 failed / 13 ignored (attended or by-hand tests),
  `cargo xtask e2e-host` 165 passed / 0 failed / 13 not reachable (Stream session cases: the screen
  was locked, host correctly answered `412 host_locked`; `list.forbidden.acl` uses `icacls`).
- Windows is guarded by a type-check and clippy of the whole workspace for
  `x86_64-pc-windows-msvc` from Linux (stub C toolchain, `~/.local/opt/fakecc/wincheck.sh`, not in
  the repo): clean. A real Windows build and test run is still needed before merging (CI
  `host-windows` does it).
- **Installed** for the user with `cargo xtask install-linux --release`: `~/.local/lib/gander/`,
  `~/.local/bin/gander`, app-menu entry `fyi.arlo.Gander`, icons, sign-in start on. Running now;
  listens on 127.0.0.1, ::1 and the two tailnet addresses only, port 42637.

## What works on Linux

| Area | How |
| --- | --- |
| Shares, browse, fetch, hash, zip, search | openat2 per-segment resolver (symlinks, magic links, mounts refused), inotify watcher, bounded-walk search |
| Config and identity | XDG dirs, 0700/0600, atomic owner-only writes; key protected by file mode only |
| Network | getifaddrs + netlink watcher, Tailscale LocalAPI unix socket (WhoIs verified live), exclusive bind |
| Session | GNOME ScreenSaver + logind lock (fails closed), Mutter idle, UPower, logind/GNOME inhibitors |
| Previews and thumbnails | contained `gander-render` (rlimits, process group, PDEATHSIG, no_new_privs); images, RAW, PDF (poppler), Office (LibreOffice headless), video posters (GStreamer) |
| Stream | portal RemoteDesktop+ScreenCast, GStreamer encode (VA-API, x264 fallback) into webrtc-rs, input via portal, app-only PipeWire sound, portal clipboard, freedesktop launch without a shell |
| Host UI | eframe on XWayland (native Wayland fails, see below), AppIndicator tray, portal folder dialog, freedesktop notifications, single instance, autostart |
| Install | `cargo xtask install-linux` / `uninstall-linux`, per user, no root |

## Needs the owner

1. **Stream end to end** (screen unlock + click "Share" on the GNOME dialog). Try from the phone, or:
   `cargo run -p gander-stream --example portal_probe -- --share --input`. Unverified live: restore
   token, clipboard transfer, keysym typing, app sound capture (PipeWire test streams stayed in
   `init` here), scaled displays.
2. **Tray icon**: no StatusNotifier host is running (the Ubuntu AppIndicators extension is disabled).
   `gnome-extensions enable ubuntu-appindicators@ubuntu.com` to show it; otherwise open Gander from
   the app menu.
3. **`deny.toml`**: the GTK 3 crates (tray) trigger "unmaintained" advisories RUSTSEC-2024-0411..0420,
   RUSTSEC-2024-0370 (proc-macro-error, build only), RUSTSEC-2024-0429 (glib `VariantStrIter`, not
   used). The edit was not made; decide whether to ignore them or move the tray to a non-GTK
   StatusNotifier implementation. `cargo deny` will fail until then.
4. **`docs/security.md`**: proposed Linux text, not applied (owner-gated):
   - Paths: openat2 with RESOLVE_BENEATH/NO_SYMLINKS/NO_MAGICLINKS/NO_XDEV from the share root
     handle; symlinks, magic links and mounts inside a share refused; FIFOs, sockets, devices never
     opened; every handle checked through /proc/self/fd.
   - Keys: host key protected by file permissions only (no DPAPI); a copy works elsewhere, treat it
     like an SSH private key.
   - Lock: Stream refused unless a lock source positively reports unlocked, none reports locked and
     logind reports the session active; unknown counts as locked.
   - Render worker: rlimits (data 512 MiB, CPU 20 s, 256 fds, 64 MiB files, no core), own process
     group killed after each job, no_new_privs, minimal environment, file as read-only fd; no
     low-integrity equivalent, so the worker keeps the user's file access.
   - Stream: always attended (GNOME dialog per session); pointer limited to the shared window by the
     compositor, but Gander cannot check whether another window covers a point, and keys go to the
     focused window; sound only from the launched process tree's PipeWire streams, no fallback;
     handlers from freedesktop files, `Exec` without a shell; executables, scripts, `.desktop`,
     packages, terminals, interpreters and browsers refused; closing sends SIGTERM (usually no
     "save changes?" prompt).
   - Firewall: never changed on Linux (needs root); with ufw/nftables open the port on the tailnet
     interface only.
5. **Behaviour differences to accept or change**:
   - Browsers are refused for Stream on Linux (browser detection is Windows-only).
   - On NTFS/FAT/exFAT and FUSE mounts the execute bit is ignored for the Stream refusal (ntfs-3g
     shows every file 0755); ELF, `#!`, `MZ` and the extension list still refuse.
   - The settings window runs through XWayland: native Wayland failed (`wl_surface` protocol error
     with a 1x1 root window, and Wayland ignores the positions toasts and the viewing pill need).
     `GANDER_UI_BACKEND=wayland` forces it.
   - Renderer names in `preview/info` keep the Windows names (`windows_pdf`, `wic`) for wire
     compatibility.
6. **Real Windows run** of `cargo xtask test-all` before merging (session moved `session/mod.rs`
   to `session/windows.rs`, worker split into `worker/windows.rs`; type-checked only).

## Bugs found while installing

- The installed host panicked at start: the tray probe called `block_on` inside the host's tokio
  runtime (the worker's smoke ran with `--no-ui`). Fixed by probing on its own thread; regression
  test added.

## Tooling added outside the repo (no sudo)

- CMake 3.31.10 in `~/.local/opt/cmake` (official tarball, SHA-256 checked) for libopus.
- `rustup target add x86_64-pc-windows-msvc` and `~/.local/opt/fakecc/` (Windows type-check stubs).
