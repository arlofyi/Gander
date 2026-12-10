<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/gander-lockup-reversed.svg">
    <img src="brand/gander-lockup.svg" alt="Gander" width="364" height="100">
  </picture>
</p>

# Gander

**Have a gander at your files: on your phone, from your own computer, over your own private network.**

You already have your phone and your computer on a private network such as Tailscale. This app
uses that connection so you can browse the folders you choose to share and, for each file, decide
where it gets opened:

| Mode | What happens | Uses whose resources |
| --- | --- | --- |
| **Preview** | The computer makes a quick preview (thumbnail, page images, text) | Computer, a little |
| **Fetch** | The file is sent to your phone and opened with a phone app | Phone |
| **Stream** | The file opens in the real desktop app on your computer, and only that window is streamed to your phone | Computer |

Example: a `.pptx` can be fetched and opened in a phone office app, or streamed from PowerPoint
on the computer. A `.blend` file can't be opened on a phone at all, so you stream Blender.

## What it is not

- Not a cloud drive. No account, no servers of ours, nothing leaves your private network. (Your
  VPN may relay traffic through its own servers when a direct path is unavailable; see
  [A note on relays](#a-note-on-relays).)
- Not full remote desktop. You see one app window for one file, not your whole machine.
- Not a sync tool. Files stay where they are unless you choose to fetch them.

## Requirements

- A private network between your devices: Tailscale, Headscale, ZeroTier, or WireGuard.
- The host app on each computer you want to reach. The mobile app on your phone or tablet.

## A note on relays

Gander has no relay or cloud service of its own. It reaches your computer over the private
network you already run, and that network decides the path. When the phone and the computer
cannot connect directly (strict NAT, mobile data, a locked-down Wi-Fi), Tailscale may route the
traffic through its DERP relay servers instead. Other private networks have their own
equivalents. What that means for you:

- **Still end-to-end encrypted.** The relay carries WireGuard packets it cannot read, and Gander
  adds its own layer: TLS pinned to your computer's certificate, and for Stream, WebRTC's
  DTLS-SRTP. A relay can slow a connection down; it cannot read or change what is in it.
- **Slower.** A relayed path adds latency and often lowers throughput. Browsing and previews
  feel it a little, large fetches take longer, and Stream may be choppy or unusable.
- **Gander tells you.** The phone app marks a relayed computer, warns before a stream starts over
  a relayed path, and the host's Network window shows the path for each device.
- **Nothing else leaves.** No Gander server, no account, no telemetry by default.

## Status

Version 0.1.1 (Windows host; Android app 0.1.0), in development and not yet released as a signed build. Built and tested: the
Windows host (tray app, shares, pairing, Preview, Fetch, folder zips, deep-zoom previews, Windows
Search), the Android client for it (including the Files-app integration), and the Stream stack
(window capture, hardware H.264, WebRTC, sound from the streamed app, input, session lifecycle, the
phone viewer and the opt-in clipboard text bridge). A per-user MSI is built by
`cargo xtask installer-build`. See [`docs/context.md`](./docs/context.md) for the current state and
next steps, and [`docs/`](./docs) for the vision, research, architecture, security model, specs
and plan.

## Linux host

The host also runs on Linux (built and tested on Ubuntu 26.04 with GNOME on Wayland; decisions in
[`docs/decisions/0009-linux-host.md`](./docs/decisions/0009-linux-host.md)). It installs per user,
from a checkout, without root:

```sh
cargo xtask install-linux            # release build, then installs into ~/.local
cargo xtask uninstall-linux          # removes exactly what the install wrote
```

The install puts the binaries in `~/.local/lib/gander/`, a `gander` launcher in `~/.local/bin/`,
a "Gander" entry and its icon in your app menu, and turns on "start when I sign in"
(`~/.config/autostart/gander.desktop`; the switch in Settings or `gander --autostart off` turns it
off). `--prefix <dir>` installs somewhere else. Running it again updates in place. Uninstalling
keeps your configuration and paired devices (`~/.config/gander`, `~/.local/share/gander`).

Build needs: Rust (stable), CMake 3.16 or newer, `pkg-config` and the GTK 3 and
libayatana-appindicator3 development packages. At run time, `pdftoppm` (poppler-utils) and
LibreOffice give PDF and Office previews, and Stream uses GStreamer (`gst-launch-1.0` with the
PipeWire and x264 plugins). `cargo xtask preflight` says what is missing.

What is different from Windows:

- **Stream asks on the computer.** Wayland lets an app capture a window or send input only through
  the desktop's screen-sharing dialog, so each Stream session waits for someone at the computer
  to pick the window and allow it. GNOME also shows its own "screen is being shared" indicator
  for as long as it runs.
- **No firewall changes.** The host binds only to loopback and your private-network address, as
  on Windows, but it never edits firewall rules (that needs root). If you run `ufw` or
  `nftables`, allow the Gander port on the private-network interface yourself.
- **The tray icon needs a tray.** On GNOME that is the AppIndicator extension (Ubuntu ships it;
  `gnome-extensions enable ubuntu-appindicators@ubuntu.com` turns it on). Without it Gander
  still runs, opens from the app menu, and tells you through desktop notifications when a device
  connects or is viewing the computer.
- **The windows use XWayland** when it is available, because the tray-and-toast window design
  does not work on native Wayland yet (`GANDER_UI_BACKEND=wayland` forces it).
- **The host key is protected by file permissions only** (mode 0600, like an SSH key), since there
  is no DPAPI equivalent without a keyring prompt.

## Design

<p align="center">
  <img src="docs/design/mockups/png/android-phone/hosts-light.png" alt="Your computers on the phone" width="200">
  <img src="docs/design/mockups/png/android-phone/sheet-light.png" alt="Choosing Preview, Fetch or Stream for a file" width="200">
  <img src="docs/design/mockups/png/android-phone/stream-live-light.png" alt="A streamed app window with the keyboard bar" width="200">
</p>
<p align="center">
  <img src="docs/design/mockups/png/windows-host/h-devices-light.png" alt="The Windows host while a phone is viewing" width="480">
</p>

The design system and screen inventory: [`docs/design/2026-11-02-ui-redesign.md`](./docs/design/2026-11-02-ui-redesign.md).
Every screen in light and dark: [`docs/design/mockups/README.md`](./docs/design/mockups/README.md),
and the clickable version in [`docs/design/mockups/index.html`](./docs/design/mockups/index.html).
The logo and icons are in [`brand/`](./brand).

## License

Apache-2.0, see [`LICENSE`](./LICENSE) ([ADR-0003](docs/decisions/0003-license.md)). Gander for
individuals is, and stays, free and complete. Paid features for organisations (central management,
DLP, MDM integration) are planned as a separate product that manages Gander rather than a locked
part of it ([ADR-0008](docs/decisions/0008-editions-and-licence-boundary.md)).
