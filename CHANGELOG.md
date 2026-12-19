# Changelog

## Unreleased

### Changed

- host-ui: new Slate & Signal tokens (`docs/design/2026-12-19-slate-and-signal.md`): neutral slate
  surfaces, teal for focus, links and progress, orange only for "someone is looking". Inter and
  JetBrains Mono are bundled (`host/gander-host/assets/fonts/`) instead of Segoe UI and Cascadia
  Mono read from the system, with a new type scale and 12/10/8 radii. New `[ui] reduce_motion`
  setting (default `false`).
- host-ui: a widget kit and motion layer for the new look. Buttons (primary, secondary, tonal, ghost,
  danger, danger outline, on-live) are 32 px high (28 compact) with a 2 px teal focus ring and a
  pointer cursor; the toggle (36 x 20, sliding knob), checkbox, a custom dropdown, the segmented
  control, infobars (info, warning, danger, live), cards, 52 px setting rows, empty states, tabular
  figures and middle-ellipsis paths are in `ui/widgets.rs`. Hover, press and the toggle tween over
  100 ms through `ui/motion.rs`; nothing repaints while idle, and the live dot is the only
  repeating motion (2.4 s). Motion is off when `[ui] reduce_motion` is set or the system asks for
  reduced animation (GNOME `enable-animations`, Windows `SPI_GETCLIENTAREAANIMATION`). Ten new
  icons, and the toast, flyout and pill code moved to `ui/overlays.rs`.
- host-ui: the `outline` token (control edges, switch tracks, field borders) now reaches 3:1
  against `bg`, `surface-1` and `surface-2` in both themes (light `#7b8990`, dark `#607178`; it was
  2.77:1 on `bg` in light and 2.83:1 on `surface-1` in dark), and the light `on-live` (ink on the
  orange) is `#142026`, 4.9:1 instead of 4.4:1. Both match the Android client's token table. A test
  pins them, and the spec table (`docs/design/2026-12-19-slate-and-signal.md` 3.1) carries the new
  values and ratios.
- host-ui: the Gander and Add a device windows draw their own 40 px title bar (`ui/chrome.rs`)
  instead of the system's: the Lens, "Gander" and the computer's name on the left, Minimise,
  Maximise or Restore (not on Add a device) and Close on the right (Close turns red on hover).
  The empty part of the bar drags the window and a double click maximises; a 5 px band round the
  window (10 px at the corners) starts a native resize. Not verified here: Windows rendering,
  Snap layouts and maximise against the taskbar.
- host-ui: a new **Home** page, the first in the sidebar and the one the window opens on
  (`ui/pages/home.rs`): a status heading ("Gander is ready", "Not reachable yet" with the reason,
  "Paused") or, while a device streams, the live card (who is viewing which file, the app, the
  elapsed time, Stop stream); a setup checklist (private network, a shared folder, a paired device,
  start at sign-in, one action each, "You're set up" with Dismiss once done; first-run hosts see
  only this); overview tiles (shares, devices online, last activity) that open their pages; and the
  five latest events. The update question and "Update available" moved from the top of every page
  to a row on Home. The sidebar is 232 px: a status block (dot, line, address in mono), 32 px rows
  with a selection bar that slides between them and counts in tabular figures, then Add a device
  and Disconnect everyone. The live band is now `live-container` with the breathing live dot, text
  in ink and Stop as the on-live button instead of a full-orange strip (Home shows the live card
  instead of the band). The kill-switch and paused notice is a warning bar. Content is centred at
  most 960 px wide.
- host-ui: the Shares page in the new look. Each folder in the list shows its path in the mono
  caption with the middle shortened (both ends of a path matter), a 2 px ink bar marks the
  chosen share; the name and folder, the options and the search settings are grouped rows with
  hairlines, the Stream default is the new dropdown, the permission matrix has 32 px rows with
  centred ticks, and Stop sharing is a quiet red link whose confirmation names the folder. With
  nothing shared the page shows one empty state with the one Share a folder action; the dialog
  has the 12 px radius, the e3 shadow and the scrim. The whole-drive warning also fires for the
  home folder on Linux and says "home folder" there. New in `ui/widgets.rs`: `danger_link`,
  `grid_row`, `field`, `group_card`, `group_row`, `group_row_with` and `Desc`.
- host-ui: the Devices page has a card per device with a glyph tile, the name, a status dot with its
  words (orange only while it streams), the network address in the mono caption beside how it
  arrives (direct or relayed), and a quiet red Revoke whose confirmation names the device;
  revoked devices are one muted list. Activity is a timeline: times in tabular figures, a band
  per day, problems tinted and still marked by icon and words, and an empty result that offers to
  clear the filter. With no devices the page shows one empty state with the one Add a device
  action.
- host-ui: the Network page is three plain sections (Listening on, Connected now, Connectivity
  check). Every problem is a tinted card that says what is wrong with the fix right under it; the
  checks that pass are one quiet list, and a running check shows a teal spinner. The Windows
  Firewall line only appears on Windows. Settings uses the new dropdown for the theme and the
  clipboard direction (no more `ComboBox`), a one-line description under the title, and names
  your desktop instead of Windows for the theme on Linux.
- host-ui: the tray flyout, the toasts and the viewing pill are redrawn (`ui/overlays.rs`). They are
  transparent windows with a clear gutter for their shadow, and the application now clears them to
  nothing instead of eframe's 70 % dark grey, so the corners are really round. The flyout is a
  320 px card: the Lens, the computer and a gear; where Gander stands; one row per connected device
  (what it is doing, how it reaches this computer, Stop on the row that streams, on a
  `live_container` tint); Add a device and Pause; Disconnect everyone in the same place every time
  (filled while someone is connected, an outline when nobody is); and a footer with Open Gander and
  Quit. Open Gander now opens Home, not Shares. The flyout fades in over 160 ms while it rises 8
  points. Toasts are as tall as their text (each is measured, so a long prompt is no longer
  clipped), slide in from the edge and sit on a raised card. The pill is a round ink capsule in
  both themes with the breathing orange dot, "Pixel 9 is viewing PowerPoint", the elapsed time
  and Stop, as wide as its sentence. The screenshots of the three keep their alpha channel
  (`ui::raster::Backdrop::Transparent`), and the tray flyout has a second one while a device streams.
- host-ui: Add a device is a two-column ceremony (`ui/pages/add_device.rs`). The QR code sits in a
  white, round card on the left (pure black on pure white in both themes, never tinted, drawn at
  a whole number of points per module so the modules stay crisp) with three numbered steps and,
  for a phone without a camera, the address to type in large mono beside it. A request shows who
  is asking (device, platform, network identity) next to the six-digit code, large, mono and in
  its two groups of three, with the warning, Deny and Allow below. After Allow the window shows a
  green check, "Device approved" and the device's name. The window is 640 px tall (it was 600) so
  the footer is not scrolled away; `cargo run -p gander-host -- --ui-smoke` writes a new
  `add-device-approved` screenshot.
- host-ui: Home tells the truth and is calmer. When the self-check finds a firewall rule or Tailscale
  Shields Up that stops devices connecting, the heading is "Needs attention" (amber dot) instead of
  "Gander is ready", and the one problem card is the first thing under it; "Gander is ready" appears
  only when nothing blocks a connection. "You're set up" is no longer a green card: it is one
  quiet, dismissable line at the bottom, and never shows while something is blocked or paused. The
  update question and "Update available" are a slim row (a hairline, no card) at the bottom, below
  the overview and the recent events; only a failed install is shown higher. Recent activity reads as
  sentences with the where or why muted ("Pixel 9 downloaded Quarterly review.pptx", "from
  Documents"; "Galaxy Tab S9 is on a new network node") and times as `14:29`, not raw `key value`
  pairs; Activity keeps the full detail. The tray flyout no longer says "Ready" while a firewall rule
  blocks devices.
- The licence texts of the bundled fonts (Inter, JetBrains Mono; SIL OFL 1.1) end
  `THIRD-PARTY-NOTICES.txt` (`installer-check` looks for them) and ship in the Linux archive as
  `Inter-LICENSE.txt` and `JetBrainsMono-OFL.txt`, plain files beside the binaries because the
  self-update refuses sub-folders.

### CI

- Release signing keys move to a `release` environment that only `v*` tag runs can use, and the
  release workflow refuses a tag whose commit is not on `main`. How to cut a release:
  `docs/release/releasing.md`.
### Fixed

- host-ui (review round 3): the demo data tells one story per picture. The default sample
  (`DemoController::sample`) is healthy ("Listening on Tailscale", "Gander is ready"); the picture
  of a blocked host is its own sample (`sample_blocked`: a Block rule and Shields Up, and nobody
  online, since a device online contradicts a block), shown by the new screenshots `home-blocked`,
  `network-blocked` and `tray-flyout-blocked`; `home-offline` also has nobody online. The
  screenshots write the share folders as the Windows host they show does (`D:/Projects`,
  `C:/Users/alice/Documents`; the page shows forward slashes on every system), and the kill-switch
  picture is at 14:29, eight seconds before the clock of the screenshots, so it, the ten-minute
  countdown and the event times agree.
- host-ui (review round 3): "Devices can't connect" is said only while nobody is connected. With a
  device connected right now a firewall rule or Shields Up reads "Some devices may be blocked"
  (sidebar, Home heading, flyout) and Network says "may not be able to reach" instead of "no phone
  can reach"; the tone, the cause card and the fix are the same.
- host-ui (review round 3): the Devices details line no longer shows the Tailscale login or the
  model code: it reads "Tailscale: pixel-9", the address and "Gander 0.1.0", and the account, the device,
  the model and the address are in the hover over it. Both Stream prompts show the "Program:
  POWERPNT.EXE" line (the second one did not), in the same colour as the text above it.
- host-ui (review round 2): the tray flyout names who is looking ("Being viewed by Pixel 9")
  whenever a stream is live, whatever else is wrong (a firewall problem, no network, paused); it
  used to show the firewall problem instead. A definite block has one severity and one name
  everywhere: a firewall rule or Tailscale Shields Up is the error tone (a red dot, a red card, a
  red "!" on Network) and says "Devices can't connect" in the sidebar, on Home and in the flyout,
  where Network already said so. With no private network, Home shows only "Not reachable yet" and
  the checklist step that fixes it: no second sentence, and no firewall card beside it.
- host-ui (review round 2): paused says it once. Home's "Paused" heading is the one line ("No
  device can connect and pairing is closed. Listening again in 9:52."); the kill-switch bar no
  longer repeats "pairing is closed" or promises "paired devices can reconnect" beside it (it says
  so only when Gander is not paused), and Network calls it "Gander is paused", not "The listener
  is paused".
- host-ui (review round 2): "This switch is not saved" is wording of the test double and the
  demo data only; a real host reads its sign-in task from the Task Scheduler (or the autostart
  file on Linux), so the switch is on only when the task is registered. The sample now shows the
  switch on with no caveat, and the Settings test uses a caveat a real host produces.
- host-ui (review round 2): less jargon and fewer repeated words. Refusals and closings are
  sentences ("not a paired device", "you closed it"), "on a new network node" is "connected from a
  different device", "Pairing opened" is "You opened Add a device", the login is not in the "was
  paired" line, "tailnet" is "private network", UDP is "the direct connection", "list, preview,
  fetch" is "can browse, preview and download", and Settings' "Listener" is "Connection". The
  Stream approval toast says "It opens in PowerPoint, signed by Microsoft Corporation" and, under
  it, a visible muted mono line "Program: POWERPNT.EXE" (an approval is for that executable, so
  what runs is never hover-only; the line is part of the toast's measured height); the pairing toast gives the code it should show and no login; no
  toast tells the owner which button to press, and both Stream prompts end in Allow / Deny.
- host-ui (review round 2): smaller things. The live band on every page shows the file and the
  time, then a divider, then "It can click and type in that window", instead of one run-on line; the manual pairing
  values are the same size; a Share a folder dialog dims a light page more (`dialog_scrim`); empty
  states have a semibold title and a 13 px body; the overview tile caption is one line again; the
  demo devices have their own addresses and "Acme" is capitalised. Home's "Recent activity"
  lists five events when there is room and three or four when a bar or the paused heading has
  used it, so the update question stays in view at 1040 x 700 in the kill-switch state too.
- host-ui (review round 1): a screen has one filled button. On Shares, "Share a folder" steps back
  to a secondary button while there are unsaved changes and Save is the filled one. A revoked
  device is a name and when it was revoked, without a network address.
- host-ui (review round 1): window chrome. The Gander and Add a device windows keep the custom
  title bar on every system (owner's choice) and draw a 1 px `line` border round the window
  (`chrome::window_border`; not when maximised), so a window on a window of the same tone has an
  edge. **Windows 11: compile-only on Linux, verify on Windows 11.** `chrome::polish_native_window`
  gives the undecorated windows the system's rounded corners (`DwmSetWindowAttribute`,
  `DWMWA_WINDOW_CORNER_PREFERENCE` = `DWMWCP_ROUND`) and a DWM shadow
  (`DwmExtendFrameIntoClientArea`, 1 px margin); the window's handle is found among the UI
  thread's windows by its title because eframe does not hand out the handle of a child viewport
  (the tray flyout's window is now titled "Gander menu" so the match is exact). It type-checks
  against `windows-sys` for `x86_64-pc-windows-msvc`; the host needs the `Win32_Graphics_Dwm` and
  `Win32_UI_Controls` features of `windows-sys`. To check on Windows 11: round corners, a shadow on
  all four sides, no 1 px seam at the top edge, resize and drag unchanged. Windows 10 keeps square
  corners. Snap Layouts (the flyout on the Maximise button) are not done: they need
  `WM_NCHITTEST` handling.
- host-ui (review round 1): the overlays no longer assume a transparent window. The toasts and the
  flyout sit 8 points from the screen's edge (`screen::MARGIN`, was 0), so an opaque fallback is
  never flush against it. The viewing pill's window is exactly the pill (it had a 12 point clear
  gutter that took the clicks meant for the window under it); it has an outline instead of a
  shadow. eframe does not say whether it got a transparent framebuffer, so where a desktop cannot
  give one the pill's corners show the window's clear colour, which against its dark ink is
  hardly visible. The flyout's header says "Settings" next to its gear (the gear alone read as a
  sun) and its Lens tile has an edge in the dark theme, where it vanished into the card.
- host-ui (review round 1): the live dot breathes at about 14 frames a second (`motion::BREATH_FRAME`
  is 70 ms, was 33), so a stream costs the integrated GPU less in every window that shows it. The
  operating system's "reduce animation" setting is no longer read once, synchronously, on the first
  window: `motion::refresh_os_preference` asks on a thread of its own at start-up and whenever a
  session opens, the UI reads the cached answer, and a late answer is picked up on the next frame.
  KDE's `AnimationDurationFactor=0` (`kdeglobals`) counts, besides GNOME's `enable-animations`.
- host-ui (review round 1): Home fits at 1040 x 700, so the update question is no longer cut off at
  the bottom. A firewall problem is one heading and the card under it (the heading no longer
  repeats the card's sentence); event rows are the spec's 32 px; the overview tiles are 104 px
  high and wrap their caption to two lines instead of cutting "Galaxy Tab S9 is on a new network
  n..."; "1 min ago" is set smaller than the counts so the counts lead. The update question has
  its own words ("Check daily" / "Not now", and a one-line explanation), so first run no longer
  shows two "Turn on" buttons. Pages are padded 32 at the sides and above (was 24 above).
- host-ui (review round 1): the empty-state mark is the Lens drawn as a thin one-colour line mark
  in `text_3` (`glyphs::lens_muted`), not the dark app-icon tile faded to grey, which was a heavy
  block on a card.
- host-ui (review round 1): the pairing QR code is drawn in whole physical pixels per module
  (`qr_pixel_scale`, texture of one texel per module, image placed on the pixel grid), chosen in
  pixels and not points, so the modules are even at 125 % and 150 % scaling. The manual details
  next to it are rows of Address, Name and Port (mono values) instead of a pile of values with a
  lower-case "port".
- docs: the bundled-fonts README said the licences ship under `licenses/` in the Linux archive;
  they are plain files at the top level of `gander-<version>/`.
- host-ui (review round 1): the pairing and dialog copy says one thing once. A request asks "Only
  allow it if the code on your phone matches." (the button says Allow, so the text no longer says
  "approve") and tells the owner to click Deny once, not twice. After Allow the window names the
  device in its heading ("Pixel 9 was allowed") and says "Done." instead of "Pairing is closed."
  The Share a folder dialog has Cancel and Share folder at the width of their words, at the right,
  and no stray leading dot before "list, preview, fetch". The Stream approval prompt names the app
  first ("It opens in PowerPoint (POWERPNT.EXE, signed by Microsoft Corporation)"), keeping the
  exact program and its publisher in the text because that is the one prompt where it matters.
  A 14-space run inside a string literal in Add a device is gone.
- host-ui (review round 1): Devices lists the devices that are here now first (a device that
  streams, then the connected ones, then the rest by name) and no longer puts a red Revoke on every
  card. Each card has a More menu (`more_menu` in `ui/widgets.rs`) with Revoke, and the named
  confirmation ("Revoke Pixel 9?", Cancel, Yes, revoke) is unchanged. The headline is the status
  and "Android, paired 21 Oct 2026"; the folders and how the device reaches this computer ("direct",
  "relayed") are one plain row, and the technical facts (network login, address, model code, app
  version) are a quiet line under it.
- host-ui (review round 1): Network puts the problem first. "Needs attention" is the top of the page
  and holds every failed check and a relayed device, each with what to do; "See details" on Home
  lands on it. What works follows (the sockets, how devices are identified, who is connected, the
  checks that passed). The Adapter and Interface rows, which repeated "Tailscale" three times, are
  one row, "Devices are identified by"; the interface name is on hover. "relayed (DERP)" is
  "relayed" (a relay server is explained on hover and in the problem card).
- host-ui (review round 1): Settings is one card per section with hairlines between its rows
  (General, Updates, Listener, Streaming, Storage) and an icon column that is 20 px wide on every
  row, so every title starts at the same edge. A description wraps at a readable measure instead of
  running to the controls; the Port line is short enough not to wrap under the field.
- host-ui (review round 1): Activity is a timeline of sentences, not a dump. Each event reads as
  the sentence Home uses ("Pixel 9 downloaded Quarterly review.pptx", "from Documents") with its
  time as `14:29` under a heading per day ("Today", "Yesterday", "Sat 31 Oct", "9 Dec 2025"); the
  Device and Detail columns and the internal event names are gone from the page. The technical
  record of an event (its kind, the device id, the address it came from, every field, the date and
  time) is on hover. Dates elsewhere are written with the month spelled out ("21 Oct 2026",
  "Last checked 2 Nov 2026, 14:07"), never `2026-10-21`.
- host-ui (review round 1): the sidebar status follows the worst state, in the order Home's heading
  does: "Paused", "Not reachable yet", "Needs attention", and only then the green "Listening on
  Tailscale". It no longer says "Listening" while Home says "Needs attention". The status block
  wraps inside the fixed 232 px sidebar, so a long line (no private network) no longer widens it
  and clips the page. A paused listener is one "Paused" heading on Home with its countdown and
  Resume now (the one filled button there) instead of two banners and three countdowns; the
  firewall warning waits while paused; other pages show one bar with Resume now. The kill-switch
  bar says what ended and has Dismiss only. Home says "Gander is ready" only for a host that can
  be used (a private network, a shared folder, a paired device); a new host says "Finish setting
  up" with the next step as the page's one filled button. Add a device in the sidebar is a
  secondary button: the page owns the one filled button of a screen.
- Android: folders with more than a few dozen entries showed "Gander can't reach <computer>" although
  the host had answered. The response body was read on the main thread after `Call.await()`
  resumed there; when the body was not yet buffered, Android threw `NetworkOnMainThreadException`,
  which the client mapped to a connectivity error. API calls, previews and thumbnails now read
  their bodies on `Dispatchers.IO`.
- host-windows: `gander-stream`'s `build.rs` exports the GPU-selection symbols from every test
  and example, but the Linux-only `linux_gst` test and `portal_probe` example linked nothing from
  the crate on Windows, so `link.exe` failed (LNK2001 `NvOptimusEnablement`). Both now keep the
  symbols linked there; the `linux_gst` suite moved to `tests/linux_gst/suite.rs`.
- host-linux: `real_monitor_reports_this_computer` skips on a machine with no desktop session
  (the CI runner has neither GNOME ScreenSaver nor a logind session) instead of panicking.
- Tests that had never run in CI (an earlier failure stopped `cargo test`): the index test marks
  `.hidden` with the hidden attribute on Windows (Windows hides by attribute, not by a leading
  dot); the worker's wall-clock test raises the memory cap so the 1 GB picture cannot hit it
  first; host-linux installs `gstreamer1.0-libav` so video posters can decode H.264.
- The test window's pipe-DACL check accepts SDDL's `LA` alias: the Windows runner runs as the
  built-in Administrator (RID 500), which SDDL does not write as a full SID.
- client-android and docs run on every pull request (no path filter), so they can be required
  checks on `main`.

### Docs

- ADR-0003 (licence) Accepted: Apache-2.0. New ADR-0008: open core, with organisation features in
  a separate commercial Console. New spec and backlog plan for editions and organisation features
  (`docs/specs/2026-11-03-editions-and-org-features.md`, WP-90..9F) and Phase 4 individual value
  adds (WP-74..78); roadmap Phase 5, architecture and README licence section updated.
- Self-update, host side (ADR-0010, U1): `gander_core::update` reads the schema 1 release
  manifest, verifies its ECDSA P-256 signature against the compiled-in release key
  (`release/update-key.pub.pem`) before parsing, offers only newer non-pre-release versions,
  ignores a manifest older than the highest one verified, and checks downloads by size and
  SHA-256 (shared vectors in `protocol/test-vectors/update.json`). `gander_host::update` checks
  GitHub after the owner agrees (`[updates] check`, asked once on the Home banner; 2 minutes after
  start, every 24 h, Check now), talks only to GitHub hosts with `User-Agent:
  Gander-Updater/<version>` (ureq, rustls with ring, the system trust store), and installs only
  after Install: Linux per-user install (staging, plain-file-only extraction, `--version` check,
  renames, a `--post-update-check` watchdog that rolls back a new host that does not start within
  30 s, `*.old` cleanup), Windows MSI through `msiexec /passive`. Development builds never check
  or install. A Stream session or file transfer defers the restart. UI: the Home banner (consent,
  "Update available" with notes, Install / Later, progress), an "Update available" tray item, a
  desktop notification, and a Settings "Updates" section (switch, Check now, last check).
  `gander-host --version`. `install-linux` writes `lib/gander/install.json`.
- Release pipeline: `cargo xtask linux-package` (deterministic tarball, top folder
  `gander-X.Y.Z/`), `cargo xtask release-manifest` (sizes and SHA-256 of the assets) and
  `.github/workflows/release.yml` on `v*` tags (Linux tarball, MSI, signed APK with its signer
  certificate hash, the manifest signed with `openssl`, `SHA256SUMS`, `gh release create`).
- Workspace version 0.2.0.
- Search index and search filters (S1, `docs/specs/2026-12-10-self-update-and-search.md` Part 2):
  the host keeps a per-share name index (`gander_host::index`, redb in `<data_dir>/index/`, built
  by one lowest-priority thread per share through the path resolver: `show_hidden`, hidden
  patterns, always-omitted names, no links followed; folders on the per-share `index_skip` list,
  default `node_modules`, `.git`, `target`, `__pycache__`, `.cache`, `.gradle`, `.venv`, `venv`,
  `.next`, `dist`, `build`, are names but not descended; 2,000,000 entries at most; paused while a
  Stream session runs; refreshed every 30 minutes by folder mtime and at once for folders the
  watcher reports; deleted and rebuilt when stale or corrupt). `/search` answers from it
  (`via: "index"`, `n1.` cursors) once it is built and `/shares` says `search: "indexed"`; every
  hit is resolved again through `ShareRoot::resolve` and the listing filter. New optional
  parameters `kind`, `type` (extension groups, `gander_core::filetypes`, exported as
  `protocol/test-vectors/filetypes.json`), `modified_after`, `modified_before` and `sort`
  (`relevance`, `modified`, `name`, `size`) for every search path; unknown values are
  `bad_request`. Names match folded (NFKD, no diacritics, lower case), every word anywhere
  (`protocol/test-vectors/search.json`). On Linux `scope=content` asks GNOME LocalSearch when the
  folder is inside its indexed folders (`via: "localsearch"`, `l1.` cursors); otherwise the
  answer carries `content_unavailable: true`. The Shares page shows each share's index state,
  edits the skip list and offers "Let GNOME index this folder for content search". Measurements:
  `docs/specs/2026-12-10-search-index-findings.md`.
- Linux host wiring: `gander-host` on Linux is the full host. XDG directories (config, data,
  cache), the owner-only config store for the configuration and the host key, Browse/Fetch,
  previews and thumbnails (`gander-render` beside the host), folder zips, events (logind/GNOME
  lock, idle, UPower, inotify watches), Tailscale identity, exclusive binds, the firewall
  self-check, and Stream: the portal engine (`stream::linux_engine`), the
  `lifecycle::linux::LinuxPlatform` (launch through the GNOME share dialog, restore token in the
  data directory, the portal session closed when a stream ends and by the kill switch), and a
  hard refusal of programs and scripts (ELF, `#!`, execute bit, refused extensions) before any
  app is chosen. The host name comes from the kernel when `HOSTNAME` is not exported; the
  missing-worker message no longer names `.exe`.
### Host (Linux, Rust)

- Linux path resolver (`gander_win::path`, ADR-0009 #3): per-segment `openat2` with
  `RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS | RESOLVE_NO_XDEV` from an
  `O_PATH` root, symlinks, magic links and mount points refused as `reparse_point`, FIFOs, sockets
  and devices never opened (`forbidden`), the final item reopened `O_RDONLY | O_NOFOLLOW` and
  checked to be the same inode, step 7 through `/proc/self/fd`; listing through the handle
  (`getdents64` + `statx`), dot-files hidden, non-UTF-8 names counted as `unlistable`.
- `paths.json`: five POSIX vectors (case-sensitive duplicates, `/proc/self/fd` and
  `/proc/self/root` links, a FIFO, NUL in a name) and the `fifos` fixture key; the Linux runner
  passes 64 of 67 vectors (the three Windows reparse-tag fixtures are skipped with a reason).
- Linux directory watcher (`gander_win::watch`) on inotify, same `Watcher`/`Batch` API: shared
  descriptors per directory, queue overflow reported to every watch, `ended` on deletion.
- Linux config store (`gander_win::config_store`, ADR-0009 #2): `$XDG_CONFIG_HOME/gander` 0700,
  files 0600 written via temp file + `fsync` + `renameat` through the directory handle,
  `O_NOFOLLOW`, a symlinked or foreign-owned config directory refused; `PlatformConfigStore` on
  both OSes; XDG data and cache directories.
- Linux thumbnail identity (device, inode, size, mtime in ns) and `search::IndexSession`, which
  reports no index so the host answers searches from its bounded walk.
- Linux host (ADR-0009): `gander_win::net` on Linux: interfaces from `getifaddrs` (the
  `tailscale*` TUN device is reported as the Tailscale adapter), address and link changes from a
  netlink route socket, the Tailscale LocalAPI over `/run/tailscale/tailscaled.sock` with the CLI
  as fallback, `/proc/self/net/tcp{,6}` for this process's listeners, exclusive binding by
  turning `SO_REUSEADDR`/`SO_REUSEPORT` off, and a read-only ufw summary for the self-check.
- Linux host: `gander_win::session` on Linux: lock state from GNOME ScreenSaver and logind
  `LockedHint`/`Active` (fail closed), lock and unlock signals with a 15 s re-query, idle time
  from Mutter's IdleMonitor, power from UPower, keep-awake through logind and GNOME session
  inhibitors; `gander_win::sysinfo::os_version` from os-release and the kernel release. The
  session state types moved to `session/state.rs` and the Windows code to `session/windows.rs`
  (no behaviour change).
- Linux render worker (ADR-0009 #11): `gander-render` builds and runs on Linux. Each job runs in
  its own process group with `RLIMIT_DATA` 512 MiB (`RLIMIT_AS` 2 GiB backstop), `RLIMIT_CPU`
  20 s plus a host-side CPU poll, `RLIMIT_NOFILE`, `RLIMIT_FSIZE`, no core files,
  `PR_SET_NO_NEW_PRIVS`, `PR_SET_PDEATHSIG`, nice 10, a clean environment and only stdio plus the
  file (read-only, fd 3); the whole group is killed after every job and at the wall-clock
  timeout.
- Linux renderers: images through the `image` crate (EXIF orientation, pixel and allocation
  limits; large photos scaled before the RGBA conversion), RAW embedded previews, PDF thumbnails,
  pages, tiles and page counts through poppler (`pdfinfo`, `pdftoppm`), video posters and audio
  cover art through GStreamer (`gst-video-thumbnailer`, `gst-audio-thumbnailer`, first-frame
  `gst-launch-1.0` fallback), Office embedded thumbnails (EMF unsupported). No shell-thumbnail
  fallback on Linux ("unsupported").
- Linux Office previews through LibreOffice headless: private profile, own process group killed
  and waited for (plus any process carrying the profile URL), no display or session bus in its
  environment, `RLIMIT_DATA` 2 GiB; found in `/usr/lib/libreoffice/program` or on `PATH`.
- `preview` (runner, service, LibreOffice), `thumbs::service` and `render::worker` build on Linux;
  `preview::procs` reads `/proc` there. The worker spawner's shared types moved to
  `render/worker.rs` with `worker/windows.rs` and `worker/linux.rs` behind them (Windows code
  unchanged).
- Linux Stream (ADR-0009 #6): `gander_win::portal`, one xdg-desktop-portal RemoteDesktop session
  with a ScreenCast window source per Stream session (the owner picks the window in the GNOME
  dialog; restore token kept owner-only), plus a registry that maps the engine's window handle to
  that session and the started process.
- Linux Stream capture: `gander_stream::linux::GstSource` runs a `gst-launch-1.0` child
  (`pipewiresrc` -> `vah264enc` when it works, else `x264enc` -> RTP over a pipe) and rebuilds
  access units; pause, keyframes, large bitrate changes and window resizes restart the child
  (about 150 ms, IDR first).
- Linux Stream sound: `gander_stream::linux::PipeWireAudio` captures only the PipeWire playback
  streams of the launched process tree (`pw-dump`, server-recorded pids, no fallback to a device)
  into the existing Opus path.
- Linux input, clipboard and lock/power adapters: `gander_win::input` and `gander_win::clipboard`
  on the portal session (evdev keys, Unicode keysyms, wheel notches; text clipboard, 64 KiB),
  `gander_stream::linux::{SessionLock, SystemPower, engine_deps}`.
- Linux launch and associations (ADR-0009 #10): `gander_win::assoc` resolves handlers from
  `mimeapps.list`, `mimeinfo.cache` and `.desktop` files without running anything and refuses
  ELF, `#!` and executable files, `.desktop`/AppImage/`.deb`/`.rpm`/`.run`/`.sh`/Flatpak/Snap
  bundles, shells, interpreters, terminals, installers and (for now) browsers; `gander_win::launch`
  expands `Exec` without a shell and starts the app in its own session.
- `cargo run -p gander-stream --example portal_probe [-- --share [--input]]`: the owner's
  attended check of the portal, the encoder and the capture.
- Linux host UI (ADR-0009 #13): single instance per data directory (`flock` on
  `$XDG_RUNTIME_DIR/gander/<key>.lock`, `--open` over a same-user unix socket), the tray as an
  AppIndicator on its own GTK thread (libappindicator; the tray-only loop wakes on a condition
  variable), desktop notifications through `org.freedesktop.Notifications` (the "is viewing"
  notice with critical urgency), the folder dialog through the xdg-desktop-portal FileChooser
  (rfd), the windows on XWayland by default (native Wayland measured not to work with the
  session design; `GANDER_UI_BACKEND` overrides) with the `fyi.arlo.Gander` app id, and output
  that would be discarded sent to `host.log`.
- Linux autostart (ADR-0009 #14): `gander-host --autostart on|off|status` and the Settings switch
  write `$XDG_CONFIG_HOME/autostart/gander.desktop` (Exec quoted by the Desktop Entry rules,
  pointing at the installed launcher).
- Host key on Unix: created in a 0700 folder, never read or written through a symbolic link, a
  loosened file narrowed back to 0600.
- `cargo xtask install-linux [--prefix <dir>] [--no-build] [--no-autostart]` and
  `uninstall-linux`: per-user install of the release host and worker into `~/.local/lib/gander`,
  the `gander` launcher, the `fyi.arlo.Gander.desktop` menu entry and hicolor icons (rendered from
  `brand/`), and the autostart entry through the host itself; idempotent, no root.
- `cargo xtask preflight` on Linux: Windows-only checks skipped with a reason, the Android
  toolchain optional, new checks for CMake, the GStreamer elements, `pdftoppm`, `soffice` and the
  portal interfaces; free disk measured with `df`. `test-all` gains a `linux-packaging` step
  (`desktop-file-validate` on the menu entry, icon rendering).
- CI: `host-linux` workflow (ubuntu-latest): fmt, clippy, build, test, vectors-check, preflight
  (report only) and an install/uninstall round trip into a temporary prefix.
- UI code made warning-free on Rust 1.100 (`f32` literal fallback, `as_chunks`), and the sample
  shares and Task Scheduler tests made platform-correct so the UI tests pass on Linux.

### Client (Android): self-update (U2)

- Version 0.2.0 from one place (`gander.version` in `client/android/gradle.properties`),
  `versionCode = major*10000 + minor*100 + patch` (200). The release build is signed when
  `GANDER_KEYSTORE`, `GANDER_KEYSTORE_PASSWORD`, `GANDER_KEY_ALIAS` and `GANDER_KEY_PASSWORD` are
  set, and stays unsigned without them.
- Update check against the latest GitHub release (`UpdateChecker`): fetches
  `gander-manifest.json` and its `.sig` from `api.github.com`, `github.com` and
  `*.githubusercontent.com` only (every redirect hop checked), over a plain OkHttp client that
  sends `User-Agent: Gander-Updater/<version>` and nothing else. The ECDSA P-256 signature is
  verified with the key compiled in from `release/update-key.pub.pem` before the JSON is parsed;
  schema 1, unknown fields ignored, only newer non-pre-release versions, and the highest verified
  version stored so an older signed manifest is refused.
- Off until the user agrees: a one-time card on the shares screen and Settings > About & updates
  (version, switch, Check now, the update with its notes, Install, Later). When on, WorkManager
  checks once a day on a connected network and posts one notification per version in the new
  `updates` channel; background failures stay silent.
- Install: the APK is downloaded to `cacheDir/updates/`, checked for size and SHA-256, its
  signing certificate must equal both the manifest's `signer_sha256` and the running app's own,
  then Gander asks to be allowed to install apps if needed and hands the APK to a
  `PackageInstaller` session (`REQUEST_INSTALL_PACKAGES`). Debug builds show updates but never
  install them.
- Unit tests with signed test vectors (a throw-away test key) for signature checks, manifest
  parsing, version order, rollback refusal, the host allowlist, the download check and the
  signer rule.
### Client (Android): search and offline (S2, spec 2026-12-10 Part 3)

- Offline is visible: a folder shown from its saved copy carries "Offline: showing the copy from
  <relative time>" with Retry and Connection help; a folder never opened before says there is no
  saved copy and that the computer can't be reached, with Retry and Connection help (the
  computer's details screen). The shares screen's saved-copy banner gains Retry.
- Search everywhere: a search button on the shares screen searches every listable share of every
  paired computer in parallel, results grouped by share (this computer first) and shown as each
  answers; a share that fails shows its own error without hiding the rest. Inside a folder,
  search stays scoped and offers a "Search all shares" chip that carries the text over.
- Filter chips (Type with the ten extension groups, Modified, Files only / Folders only, Sort)
  sent as `type`, `modified_after`, `kind` and `sort`. A host that answers them with 400 is
  asked again without them and remembered for the session; every page is also filtered on the
  phone, because hosts before 0.2 ignore unknown parameters. Empty filtered pages follow the
  cursor (up to five pages).
- Recent searches: the last 10 per computer, on the phone only, shown while the field is empty,
  each removable, plus Clear; kept on the Search key and when a result is opened; forgotten
  with the computer.
- Faster folders: the next page is asked for at 70 % of the list instead of ten rows from the
  end; the saved listing still shows at once and is revalidated in place with its ETag.
- Protocol: `SearchVia` accepts `windows_search` and `localsearch` beside `index` and `walk`
  (unknown values stay lenient), `SearchResponse.content_unavailable`; the search parameters
  are on `GanderApi.search`. `FileTypeVectorsTest` compares the Kotlin type groups with
  `protocol/test-vectors/filetypes.json` once the host publishes it (skipped until then).

### Client (Android): Slate & Signal UI (2026-12-19)

- A1 theme and tokens: the colour tokens of the new direction (`bg`, three surfaces, ink `primary`,
  teal `accent` for focus, links, progress and info, orange `live` only for "someone is looking"),
  Inter and JetBrains Mono bundled in `res/font` (SIL OFL 1.1, texts in `assets/licenses`), a full
  Material 3 type scale with tabular figures, the new shape and spacing tokens, Gander's own motion
  scheme (springs, or snap and 100 ms fades with reduced motion), a launch splash (the Lens on `bg`)
  and a JVM contrast test over the token table. The accent tokens were renamed `live` first.
- A2 component kit: selection (chips, list rows, segmented control, the browser's selection bar,
  the nav indicator) is ink and tone instead of orange; sticky keys are ink and 48 dp; buttons are
  pills with an animated press colour; the suggested action panel is a plain card with an ink tag;
  banners, status and the live label keep orange for "someone is looking" only; progress, pinned
  files and the scan frame use the teal accent. New `Skeleton.kt` (shimmer, delayed skeleton rows)
  and `Haptics.kt`. Components no longer carry inline font sizes.
- A3 screenshot harness: Roborazzi 1.82.0 on Robolectric 4.18.1 (sdk 34) renders the main screens
  (computers, shared folders, browser, file sheet and detail, pairing, settings, storage, host
  details, about and updates, lock, stream chrome, navigation shell) in empty, loading, offline and
  error states where they exist, phone and tablet, light and dark, into
  `app/src/test/screenshots`. `recordRoborazziDebug` writes them, `verifyRoborazziDebug` compares;
  a plain `testDebugUnitTest` does neither.
- A4 navigation motion: going deeper is a shared axis on X (the new screen slides 30 dp in and
  fades, mirrored on Back, 300 ms), switching between Computers, Downloads and Settings is a
  fade through, a viewer cross-fades; with "Remove animations" every change is a 100 ms fade. Predictive back
  is on (`enableOnBackInvokedCallback`), and the bottom bar slides in and out with the screen's chrome.
- A5 computers and files: the computers screen has a large title that collapses into the bar,
  host cards (radius 16, resting elevation) with presence, the relay chip and a one-line relay
  note, a designed empty state and a delayed skeleton; the shared folders of a computer are cards
  too. The browser's title collapses as the list scrolls and a breadcrumb starts at the computer;
  rows are 64 dp with a 40 dp tile (radius 12) whose thumbnail is clipped to the same shape and
  figures in tabular type; opening a folder slides the list in from the right and going up slides
  it from the left (a fade with "Remove animations"); rows and tiles animate in and out and
  selection tints to `surface-3`. Loading is one delayed skeleton (no progress bar beside it), the
  empty folder can be pulled to refresh, and a long press and a pull give a haptic tick. No inline
  font sizes remain in these screens.
- A7 thumbnail to preview: a file's thumbnail in the browser grows into its viewer as a shared
  element (and shrinks back on Back), and the viewer opens with that cached picture as its first
  frame at the picture's own proportions, with the progress card over it. The viewer's bars fade
  out after 3 seconds (longer when an accessibility service asks for more time, never while touch
  exploration is on) and a tap on the picture brings them back; the sheet closes before Preview
  opens on a phone. Reduced motion snaps the move and cross-fades. Viewers drawn on their own keep
  their bars, so the viewer tests are unchanged.
- A6 file sheet: the Preview / Fetch / Stream choice is three radio rows that say which device does
  the work (the chosen row shows the work rail, the suggested one carries an ink "Suggested" tag),
  and one full-width button at the foot runs the choice: "Preview", "Fetch 2 MB", "Open saved copy"
  or "Stream from <computer>", in orange only for Stream. Choosing gives a haptic tick and runs
  nothing; the button runs it. The header shows the file's real thumbnail (the sheet brings its own
  thumbnail scope), and size, pages or duration and date are one tabular line instead of a
  table. The tablet detail pane uses the same rows and button. Downloads: a running fetch shows its
  size, speed-smoothed time left and tabular figures; a fetch that finishes while the screen is open
  springs its check in with a ring and a confirming haptic.
- A8 stream viewer: the top bar became a floating pill over the picture (`surface` at 88 %): End in
  red, the live dot with the elapsed time in tabular figures, then zoom reset, mute and the keyboard
  bar, every control a 48 dp target. Direct touch / Trackpad is rebuilt with both titles in full:
  a second pill under the first on a phone, in the same pill on a tablet. The picture now uses the
  height the bar took. After three seconds of streaming (the accessibility-recommended time, never
  while TalkBack explores by touch) the toolbar slides away and a grab bar at the top brings it
  back; it stays while the keyboard bar, a dialog or a banner is up. Ending the stream gives a
  confirming haptic. Tests and screenshots pass `autoHideChrome = false`.
- A9 pairing, settings, storage, about, lock and licences: pairing shows "Step 2 of 3" as three ink
  segments above the screen, the code is large in both flows, and a finished pairing springs its
  check in with a ring and a confirming haptic. Settings, Storage and About are grouped cards of
  56 dp rows under Label headers in `text-3`; headers, row titles and dividers now share one left
  edge (headers were at 20 dp and rows at 16 dp). About leads with the version, puts a waiting
  update in a teal panel, and has a new "Open-source licences" row opening `LicencesScreen`
  (route `settings/licences`) with the Inter and JetBrains Mono licence texts from
  `assets/licenses/`. The lock screen is the Lens, the name, one sentence and one button, with the
  downloads note at the foot.
- A10 tablet layout: the navigation rail (96 dp, so "Computers" and "Downloads" have room) and
  the two-pane browser start at Medium width (600 dp) instead of Expanded (840 dp), unless the
  window is a phone on its side (Medium wide but under 480 dp high). The list pane is 360 dp at
  Medium and 400 dp at Expanded; the detail pane keeps at least 280 dp, so the bottom of the
  Medium range (a small tablet at 600 to 728 dp) keeps one pane with the rail and the file sheet,
  and a tablet in portrait (800 dp) gets both panes. Choosing another file changes the detail pane
  with a fade and a 24 dp slide (a 100 ms cross-fade with reduced motion). The screen margin is
  24 dp from Medium width on Computers, shared folders, Settings, Storage and About, and the large
  title lines up with the cards. Downloads joins the 600 dp reading width. The add-a-computer
  button lifts 3 dp instead of 6: on a tall window the platform's light threw the stock shadow far
  below it and left a pale gap between the button and its shadow. The detail pane's title shares
  the content's left edge. The screenshot set now draws the tablet variants inside the app shell
  (rail, reading width, list beside detail) and adds Medium-width (800 dp) and small-tablet (600 dp)
  shots of Computers, the browser with and without a file chosen, and Settings.
- Review round 1, file sheet: the three rows always come in the order Preview, Fetch, Stream (the
  suggestion is the "Suggested" tag and the preselection, never a position; a row that is not
  available keeps its place and its reason). Their look now says which is which: an available row
  rests on `surface-1` with a hairline, the chosen row is the `surface-3` tint with a 2 dp ink edge,
  and an unavailable row is sunk to the background colour with a dashed hairline, `text-3` title and
  a greyed radio (the reason stays in `text-2`, no alpha). The work rail says "Runs on <computer>" or
  "Runs on this device" instead of "Work on".
- Review round 1, browser: Office files no longer all wear the Slides glyph (a play triangle, close to
  Stream's): slides are a person at a screen, spreadsheets a table, documents an article, and a file
  the host only calls "Office" is a document. The header is 64 dp bar, tabs and chips (about 18 % of a
  phone, down from 29 %): the title is the folder's name with the path above it underneath (the
  computer, then the share and each folder above this one; the folder itself is no longer repeated as
  the last crumb), the bar slides away on scroll up and comes back on the first scroll down, and the
  chips sit tight under the tabs.
- Review round 1, Computers and wording: the gear on Computers is gone (Settings is one tap away in
  the navigation bar and rail) and the ambiguous stacked-bars icon became an SD-card glyph with its
  name next to it, "Storage". The app no longer says "this phone" or "this tablet" (about 40
  strings, pairing, errors, fetch, settings, stream): it says "this device" or "your device", so a
  tablet reads right too. The pairing summary keeps its "This phone" / "This tablet" label, which
  names the device by type on purpose.
- Review round 1, host details and forms: the host details screen is grouped cards on the Settings
  kit, like Settings and Storage: the computer's tile, name and system as a header, "this device is
  known as" and last seen as value rows, the addresses and the port in JetBrains Mono, the
  certificate fingerprint in mono in groups of four (sixteen characters to a line, only separators
  added) under its explanation, the token in its own card, and "Forget this computer" as a quiet red
  outline in a card of its own (red is filled only in the confirmation). The pairing screens, host
  details and the licence texts keep to a 600 dp column, centred, on a tablet instead of running the
  whole width; on a phone nothing changes. The screenshot set adds the foot of host details and a
  finished token replacement. "Open-source licences" is now "Font licences" (that is all the screen
  lists); a generated list of every bundled library is a follow-up. Its introduction starts on the
  cards' edge.
- Review round 1, banners and wording: a banner's rule is a short rounded bar set in from the edge
  (a full-height line was cut into a curve by the card's corners), the action under a banner's
  sentence ("Retry") starts on the sentence's left edge, and the shared-folders banner says "Cached
  2 hr. ago" as its title instead of holding a chip. The chips under the browser's tabs wrap instead
  of scrolling. Pairing's bar no
  longer repeats "Waiting for approval" (the body says it once, with the computer's name); a relayed
  computer says "Passing through a Tailscale server" under its "Relayed" chip; "Check downloads" is
  "Verify downloaded files"; the window picker shows its 30 seconds as a draining bar with the seconds
  left, and its rows are bordered buttons with a chevron. The screenshot fixtures show one file the
  same in the list and in its sheet or pane (size and thumbnail) and a device called "Pixel 9".
- Review round 1, behaviour: the segmented control (the sort order) is a 48 dp target around its 36 dp
  look. The "Remove animations" setting and TalkBack are observed instead of read once, so turning
  either on or off while a viewer or the stream is open applies at once (and the bars come back the
  moment TalkBack starts); the bars' hide timer asks the system for the recommended time each time it
  starts. A tap where a hidden viewer bar was brings the bars back (it used to be swallowed). On a
  phone the stream toolbar keeps its dot from launching to paused, and the End button says which file
  it ends to screen readers ("End Q3 review deck.pptx"). The live dot's halo now breathes (2.4 s, the
  only loop in the app; still when animations are removed), as the design document says it should.
  Follow-up, not in this round: a generated list of every bundled library on the Font licences
  screen (it lists the two typefaces only).
- Review round 2: the window picker's countdown starts once, when the picker appears (a new list of
  windows or a vanished window no longer sets it back to 30 s). The empty states' title is `text-1`
  (it was black on the dark background of the two-pane browser). The path under the browser's title has
  48 x 48 dp (at least) touch boxes inside the 64 dp bar: the name sits at the top, the boxes reach up
  behind its lower edge, the words sit below it. The browser's "Cached" chip is gone: the offline banner
  is titled "Cached 2 hr. ago · Can't reach studio-pc", as on the shared-folders screen. While the stream
  toolbar is hidden its grab bar carries the live dot (and is now a light bar with a dark edge, visible
  on the always-dark stream backdrop in dark mode too). Licence texts are shown as paragraphs, not at the
  files' 70-column wrap, and the introduction starts on the row text's edge; "Clear" under Thumbnails and
  previews is muted when there is nothing to clear; the port in host details is `text-2`; the sample deck
  thumbnail has a slate tab instead of a live-orange one. The file-sheet section of the Android client
  spec now says the three options are always listed Preview, Fetch, Stream.

## 0.1.1 - 2026-11-03

Host only (the Android app stays 0.1.0). `Gander-0.1.1-x64.msi` upgrades 0.1.0 in place.

### Host (Windows, Rust)

- Pairing: the addresses in the QR code (and in `/me`) were read once at start. A host started
  before Tailscale was up (autostart at logon, or right after the MSI) showed a QR code with no
  address, and the phone refused every scan as "damaged"; the manual-entry card showed only the
  port. They now follow the listener's plan (checked every 2 s), the QR is redrawn when they
  change, and with no address the window says the computer is not on the private network yet
  instead of showing a code.

### Build, CI and tooling

- MSI: the Windows-version launch condition read `WindowsBuild`, which Windows Installer caps at
  9600 (it reports Windows 8.1 to every package), so the 0.1.0 MSI refused to install on Windows 11.
  It now reads `CurrentBuildNumber` from the registry (`RegistrySearch`, read-only) and still
  requires build 17763 (Windows 10 1809) or later.

## 0.1.0 - 2026-11-03

The first installable build: `Gander-0.1.0-x64.msi` (per-user, unsigned, 8.2 MiB) from
`cargo xtask installer-build`. Grouped by area; newest work first within each group.

### Host (Windows, Rust)

- Stream sound is encoded by the reference libopus 1.6.1 (BSD-3-Clause) through `opusic-c`, which
  builds the C source it bundles with CMake and MSVC, instead of the pure-Rust `rusty-opus`
  (removed). **CMake 3.16 or newer is now a build requirement** for `gander-stream` (measured with
  4.4.4; no NASM, clang or bindgen; the `windows-latest` CI runner has it). Format and settings are
  unchanged: 48 kHz stereo, 20 ms, VBR 64 kbit/s, in-band FEC. The loopback test viewer decodes
  with the same binding, and a test wraps the host's packets in Ogg/Opus and checks that ffmpeg's
  independent decoder returns the 1 kHz tone (skipped without ffmpeg on `PATH`).
- Settings window on the integrated GPU: the host still exports `NvOptimusEnablement` (and AMD's
  `AmdPowerXpressRequestHighPerformance`) but with the value 0, raised to 1 only while the Stream
  engine sets up an NVIDIA or AMD encoder (the driver reads the value at run time; measured,
  `docs/specs/2026-11-03-igpu-ui-findings.md`). New `[ui] gpu = "integrated" | "discrete" | "auto"`
  (default `integrated`) picks the GPU for the windows' OpenGL context. With the default the open
  settings window loads only the Intel GL driver, is not in `nvidia-smi`, and uses 63 MB private
  memory and 24 threads instead of 191 MB and 83; NVENC still activates and streams.
- Stream sound (WP-55): the streamed window's own sound on an Opus audio track next to the video
  (one BUNDLE, payload type 111, 48 kHz stereo, 20 ms, about 64 kbit/s). Capture is WASAPI process
  loopback of the window's process tree (`gander_stream::win::ProcessLoopback`, `wasapi` 0.26),
  never the system mix: when it cannot start the session has no sound and says
  `{"t":"audio","on":false,"reason":"unavailable"}` on `control`. Encoding is libopus (see
  the entry above). The capture runs only while the
  session streams and the phone has not muted it (`{"t":"mute","on":true}`); paused, backgrounded,
  muted or ended stops the WASAPI stream. Silence is padded while the app plays nothing, so RTP time
  follows the clock. `[stream] audio = false` turns it off (no audio track, `capabilities.stream.audio`
  false); the tray tooltip, status line, live band and viewing pill add "with sound" while it flows.
  `gander-testwin`'s `tone [HZ [MS]]` now plays a quiet sine (-30 dBFS, at most 1 s); tests: the
  synthetic tone through Opus and WebRTC (1000.0 Hz detected), the gate (connect, mute, pause,
  resume), an unavailable capture, no audio track without a source, and the real process-loopback
  tone (`--ignored`) plus `engine.audio_tone` in `cargo xtask e2e-stream`. Process loopback was
  measured to capture and play while the session is locked.
- Deep-zoom tiles for large images and document pages (WP-67): `GET /v1/shares/{share}/preview/tile
  ?path=&page=&level=&x=&y=` serves 512 x 512 WebP tiles of a pyramid whose top level is the
  natural resolution (an image's own pixels after EXIF orientation, a PDF page at 300 dpi, longest
  side at most 32768) and whose level 0 is the whole page fitted in 512; each level doubles the one
  below, tiles on the right and bottom edge are smaller (never padded). The geometry is
  `gander_core::tiles` (checked against `protocol/test-vectors/tiles.json`, which the Android client
  reads too). The worker gets `RenderOp::Tile`: images are cut from the decoded frame with a WIC
  clipper and scaler so a 6000 x 4500 photo is not decoded in full per tile (the EXIF orientation
  is mapped back to stored pixels, the `image` crate is the fallback for formats WIC lacks, RAW
  previews are tiled from the embedded JPEG); PDF pages render only the tile's `SourceRect` at the
  tile size with `Windows.Data.Pdf` (the oversize quirk of the OS renderer is corrected). Word,
  Excel and LibreOffice documents are tiled from their cached PDF export; PowerPoint slides are
  pictures and have no tiles. Tiles are cached in the preview cache (1 GiB cap unchanged) by file
  identity, page, level, x and y. The preview queue gets a low-priority class (limits unchanged:
  1 per device, 2 overall): tiles start only when no page, info or metadata job is waiting, are
  dropped after 15 s without being asked again, and are evicted before pages when the queue is
  full. `preview/info` gains `tile_size`, `tile_levels` and `tile_pages` (`{width, height, levels}`
  per page, at most 512 pages; absent when no page needs a second level). `openapi.yaml` has the
  new path, schema and examples; the e2e-host suite has 22 new cases (`preview_info.tiles.*`,
  `preview_tile.*`). Measured on the development machine (Windows 11, debug worker): top-level
  tile of a 50 MP JPEG 95-115 ms, of a 27 MP PNG 85-160 ms, an A1 PDF tile 290-570 ms.

- Windows Search index for search (WP-66): `GET /v1/shares/{share}/search` is answered from the
  index when the searched folder is in its crawl scope (`ISearchCrawlScopeManager::
  IncludedInCrawlScope`, read only; Gander adds no scope and changes no indexer setting) and falls
  back to the bounded walk when it is not, when the Windows Search service is off, or on any COM or
  provider error. The statement runs through the `Search.CollatorDSO` OLE DB provider (connection
  string from `ISearchQueryHelper`, `IDataInitialize`, `IRowset`; `gander_win::search`, every call
  inside a `ComScope`). The answer says `via: "index" | "walk"`, `/shares` carries a per-share
  `search: true | "indexed"` and `/me` `capabilities.search` is `"indexed"` when any share the
  device can list is (cached 30 s). New optional `scope=name|content` query parameter: `content`
  also matches the text inside files (every word typed, the last as a prefix) through `CONTAINS`;
  on a share searched by the walk it is answered as a name search and `via: "walk"` says so. Every
  path the index returns is untrusted: the tail below the searched folder's real path (from the
  open handle) is split into segments and resolved by `ShareRoot::resolve` like any phone path
  (no `..`, ADS, 8.3 aliases, junctions or symlinks, hidden patterns, final handle inside the
  share), each ancestor and the item must pass the listing filter (hidden and system, `desktop.ini`),
  and size, times and flags come from the file, not the index; a name search also checks the
  stored name. User text never becomes SQL: control characters or more than 128 characters go to
  the walk, quotes are doubled inside the one literal, `%`, `_` and `[` are written as one-character
  classes (the dialect has no `ESCAPE`), and the full-text words are quoted prefix terms with `"`
  and `*` removed. `System.ItemUrl` is read, not `System.ItemPathDisplay`: for `.eml` files the
  latter is the mail subject, not a path (measured). Paging uses `i1.<tag>.<offset>` cursors
  (index rows consumed, bound to the query; another query is `bad_request`), 2,000 rows and 2 s
  per page, 20,000 rows deep; `partial` also when the indexer's incremental queue is not empty (its
  notification queue is ignored: it sat at a constant 114 on an idle machine). Tests: SQL builder
  and escaping unit tests, 14 integration tests with a fake index feeding hostile rows through the
  real gate and resolver (`..`, junction, ADS, 8.3, hidden file and folder, `.git`, other folders
  and schemes; paging, cursor binding, fallback, `partial`, permissions), conformance cases in
  `cargo xtask e2e-host`, and `#[ignore]`d live tests against the machine's real index
  (`host/gander-win/tests/search_index.rs`, `host/gander-host/tests/search_index.rs`). Measured
  here: a name search of a OneDrive-redirected Documents folder with thousands of matches takes 0.7 s (0.3 s without the path
  ordering), a content search 0.35 s.
- Stream: the host brings the streamed window to the front once when the phone connects, and
  once more on a resume (launch-policy step 7), through the WP-52 foreground procedure
  (`AttachThreadInput` fallback on, Alt-key trick off). Decided by
  `gander_core::lifecycle::front_on_connect`: never while locked; with someone at the computer
  only after the owner's Allow on the host prompt. It runs in the input worker before the gate
  leaves its client pause, so a window that comes forward never shows `focus_lost`; afterwards
  only the phone's `{"t":"front"}` runs it again. The outcome is logged and readable through
  `InputLink::start_front`; nothing unsolicited is sent on `control`.
- Folder download as a streamed zip (WP-68): `GET /v1/zip?share=&path=` (`fetch` permission,
  explicit request only). A bounded walk through the path resolver (listing rules, hidden patterns,
  links and junctions not followed and named in `_gander-skipped.txt` at the end) measures the
  folder and answers `413 too_large` before streaming when it is over the `[zip]` limits in
  `config.toml` (4 GiB and 20,000 entries by default, plus a 30 s budget). The archive is written
  by a new streaming ZIP writer (`gander_core::zipstream`: stored entries, data descriptors, ZIP64
  past 4 GiB or 65,535 entries, UTF-8 names, zip-slip guard) through a bounded channel, so nothing
  is buffered or staged; chunked, no Range or resume, and the task stops when the client
  disconnects. `dry_run=1` returns `{entries, bytes, skipped, cloud_only}` for the client's
  confirmation, HEAD returns the headers, `capabilities.fetch.zip` advertises the limits, two zips
  run at once at most (`429`), and one `fetch` audit event (`kind: "zip"`, counts, never file
  names) is written when the download ends. Tests: writer round trips with the `zip` reader
  (including forced ZIP64 and a 4.5 GiB `#[ignore]` run), the walk and its limits, the integration
  test `host/gander-host/tests/zip.rs` (unzip and compare with the fixture tree, limits,
  permissions, audit, the client going away) and the `zip.*` cases of `cargo xtask e2e-host`.
- Clipboard text bridge (WP-56): `clipboard.get` and `clipboard` on the stream's `control` channel,
  text only, at most 64 KiB of UTF-8 and never truncated, off unless the owner sets `[stream]
  clipboard` to `to_phone`, `from_phone` or `both` (Settings > Streaming > Clipboard text,
  in force at once). The input worker serves it behind the same gate as a click (session unlocked
  by the fail-closed lock probe, phone looking, window in front, nobody using the computer's own
  input); the answers are `clipboard`, `clipboard.ack {bytes}` and `clipboard.refused {op, reason}`
  (`disabled`, `host_locked`, `focus_lost`, `too_large`, `no_text`, `busy`, ...). The Windows
  clipboard (`gander_win::clipboard`: `OpenClipboard`, `CF_UNICODETEXT`, a message-only owner
  window, bounded retries while another application holds it, `\r\n` converted both ways). Every
  request is audited (`clipboard`: direction, session, size or reason, never the text) and a
  transfer queues a tray notification ("Pixel 9 copied text from this computer"). The setting is
  advertised as `capabilities.stream.clipboard` (omitted when off). The data-channel message
  ceiling is now 256 KiB (was 64 KiB) so a full-size text fits once escaped. Tests: policy, caps,
  codec and service unit tests, the loopback viewer set/get round trip, the settings row, and
  `host/gander-win/tests/clipboard.rs` for the real clipboard (`#[ignore]`: it saves and restores
  the user's text clipboard and skips while the session is locked).
- UI redesign (host tray and settings app, `host/gander-host/src/ui/`), from the approved design
  `docs/design/2026-11-02-ui-redesign.md` and its mockups: a theme module with the Gander colour
  tokens for light and dark, the Fluent compact type ramp (Segoe UI, Segoe UI Semibold and
  Cascadia Mono read from `C:/Windows/Fonts`, egui fonts as fallback) and the egui
  `Visuals`/`Spacing` mapping; the flat Mica approximation (mica window and nav, `layer-2` page
  with a 1 px stroke and 8 px top-left corner, `layer` cards). Follows the Windows light/dark
  setting, with a Theme setting (Use system setting / Light / Dark, saved in `ui-theme.txt` next
  to `config.toml`). One set of line icons drawn as egui shapes (`ui/glyphs.rs`, no icon font);
  the Lens mark is the committed app icon. Every window rebuilt: NavigationView with the status
  block and Add a device / Disconnect everyone at the bottom; Shares master-detail with the
  per-device permission grid (Stream column tinted when on) and the Share a folder dialog (every
  device unticked, Stream never set, whole drive or profile warns); Devices cards with identity,
  address and path, shares, Stop stream and Revoke; Add a device with the QR, three steps and the
  addresses, then the request with the large code and Deny / Allow; Activity table with a
  segmented filter; Network with listening addresses, connected paths and the connectivity
  check; Settings as Fluent setting rows. Owner decisions: the kill switch reads "Disconnect
  everyone" (window, flyout and tray menu); Allow on a pairing request stays disabled for 2 s
  after the request appears, with a countdown on the button. Being viewed: the orange live band
  in every window, an always-on-top orange pill at the top centre of the screen with Stop, and
  the kill-switch result band ("Everyone was disconnected at 14:07", Resume now while paused).
  The tray's left click opens a flyout (a borderless always-on-top egui window above the
  notification area, as `tray-icon` only offers a native menu): status, who is connected, Add a
  device, Pause 10 min, Open Gander, Disconnect everyone, Quit; double click opens Gander. Plain
  notices (device connected, is viewing, pause, kill switch) are native notifications of the tray
  icon (`Shell_NotifyIconW` `NIF_INFO`) and start no egui session; egui toasts remain only for
  what needs a button (pairing request, Stream prompts). `--ui-smoke` writes every screen in both
  themes (`<screen>.png`, `<screen>-dark.png`) and opens the flyout and one native notification
  in the native pass.
- Stream engine fix (found by `e2e-stream`): the capture pump dropped a captured frame that came
  sooner than 0.8 frame periods after the previous one (or while the encoder ring was full). WGC
  sends a frame only when the window changes, so the last repaint of a burst was lost and the
  phone kept the stale picture, repeated by keepalive, until the window changed again: measured
  with `gander-testwin park` right after an animated frame, the parked picture had not arrived
  10 s later with keyframe requests every 600 ms. The newest early frame is now held (one at a
  time, a fresh frame replaces it) and encoded as soon as it is due; the parked picture arrives in
  the first decode, under 0.75 s. Pacing is measured against now, not the capture time.
- Test host `kill` on stdin (`--test-approve` only): presses the kill switch as the tray does (every
  stream session ends, the pairing window closes, every connection drops, `kill_switch` audited)
  and answers `killed`. `gander-testwin` gains `park` (freeze with the box at its frame-0
  position, whatever repaints the window) for harnesses that must know where the box is.
- Loopback viewer (`gander_stream::testing`): `ViewerOptions::keep_data` keeps each access unit's
  bytes (`FrameRx::data`) for a decoder.

- Lens icon (host): `gander-host.exe` carries the icon and a version block (`build.rs`,
  `embed-resource`, `rc.exe` from the Windows SDK). The tray shows the lens in four states that
  differ in shape and colour (hollow grey idle, green lens with tinted glass connected, solid
  orange lens with the goose cut out streaming, grey lens with two bars paused), at the size
  Windows asks for (`SM_CXSMICON`: 16, 20, 24 or 32 px) and re-picked when the DPI changes; the
  drawn-shape code in `tray_state.rs` is gone. The Gander and Add a device windows use the app icon
  (decoded once instead of redrawn every frame).
- `gander-host --open` and one host per data directory: `--open` opens the settings window as soon
  as the tray starts (the Start menu entry). A named mutex (`gander_host::single_instance`, keyed by
  a hash of the data directory) stops a second copy from running a second tray icon beside the
  first; a second start prints "Gander is already running" and exits, and with `--open` it first
  asks the running host to open or focus its window. Checked end to end with a throwaway data
  directory and port.
- Host footprint (owner request: one process, slimmed): the tray now runs on a plain Win32
  message loop and the eframe/egui UI, its GL context and AccessKit exist only while a window or a
  toast shows (one `run_native` session each, eframe reuses its event loop); the tokio runtime has
  two workers instead of one per CPU; OpenGL, D3D11, DXGI, Media Foundation, UI Automation and
  DWM are delay-loaded. Idle with no window: 100 MB -> 32 MB working set, 96 MB -> 3.9 MB private,
  74 -> 15 threads, 3.3 % -> 0.1 % CPU (`docs/specs/2026-11-02-host-footprint.md`, ADR-0007
  evidence). `--ui-smoke` also checks that a window opens again in a second session.
- Device-test fixes (an Android tablet against the real host, 2026-11-02). Stream of packaged
  apps works: the `.png` handler Microsoft Photos (a packaged desktop app) refused
  `ActivateForFile` (`0x80270254`) and its `WinUIDesktopWin32WindowClass` window was never
  matched, so every Stream of a `.png` ended `app_unavailable`; Notepad for `.txt` failed with
  access denied (its exe is in `WindowsApps`). Packaged apps are now opened through the shell
  association handler with exactly the approved AppUserModelID, executables inside a package are
  activated rather than spawned, discovery matches the package family's own windows (preferring
  the one titled with the file) and its timeout starts after the activation call
  (`gander-win/tests/packaged_launch.rs`, ignored live test). A missing `gander-render.exe` (a
  bare `cargo run -p gander-host` builds none) is no longer silent: the host warns on the console
  and in `logs/host.log`, turns previews and thumbnails off, reports
  `capabilities.previews_unavailable` (`render_worker_missing`, `cache_unavailable`) in `/v1/me`
  and shows the reason in the tray's Settings window. The test-hooks host takes `qr <file>` on
  stdin (writes a flow A code for tests, never printed).

- Android stream window picker (`client/android`, after WP-53): the client follows the host's new
  `stream.pick`. `ClientEvent.StreamPick` (`{"type":"stream.pick","session":..,"index":n}`) is in
  the DTOs (the spec-example round trip, `ProtocolDtoTest`, passes again), and the viewer's
  window list for `stream.state pick` is now interactive: each candidate is a button that sends
  the pick on `/v1/events`, the sent row shows a spinner, and a picked window the host reports
  gone (`error app_unavailable`) says so and lets the user choose again. A pick the host gives
  up on after its 30 s (`error app_unavailable`, then `stream.state ended` reason `timeout`) now
  ends with its own message, "no window to stream", and Try again, instead of a bare timeout
  (`EndCause.APP_UNAVAILABLE`). The scroll sign was already the Windows wheel convention
  (fingers up = negative `dy`, fingers left = positive `dx`); it is now pinned by
  `StreamGesturesTest.scrollSignFollowsTheWindowsWheelConvention`, documented on
  `InputMessage.Scroll` and `StreamGestureRecognizer`, and guarded against a spec change by a
  `ProtocolDtoTest` check of the `openapi.yaml` scroll descriptions.
- Stream scroll sign (WP-54 integration, Conductor decision): `scroll` follows the Windows
  wheel convention. Positive `dy` is the wheel turned away from the user (content scrolls up,
  `+WHEEL_DELTA`), positive `dx` a right tilt; the host now passes both through unchanged
  (`gander_core::input::mapping::wheel_data`, pinned test). Before, the host negated `dy`.
- Stream session lifecycle and host visibility (WP-53): `POST /v1/stream` now starts a real
  session (201) on a host with Stream mode, and `DELETE /v1/stream/{session}?close_app=` ends it
  (204). The pure state machine (`gander_core::lifecycle`: requested -> approving -> launching ->
  window_found | pick -> streaming <-> paused -> ended) checks the preconditions in order
  (`host_locked`, `stream_busy` for the one session per host, `host_unattended` for an `ask`
  decision with nobody at the computer), shows the owner's prompts as toasts (approval: Allow
  once / Always / Deny, 60 s; someone using the computer: Allow / Not now, 10 s, unanswered per
  `[stream] idle_prompt_default`), lets the phone pick a window with the new `stream.pick`
  client message (30 s, else `app_unavailable`), holds a session whose phone dropped off for the
  120 s resume grace (`POST /v1/stream { resume }` re-offers on a new peer connection without
  relaunching), and decides `close_on_end` / `close_app` (`WM_CLOSE` only for an app Gander
  started with no other windows; never `TerminateProcess`; "left open: unsaved changes" when a
  dialog stays). `gander_host::lifecycle::StreamSessions` drives it with WP-51 launch, the WP-50
  engine and WP-52 input, ends the session on lock in every phase (fail closed), on the kill
  switch, listener pause, revocation and window close, keeps the computer awake while streaming
  (`SetThreadExecutionState`, cleared at the end; power settings untouched), restores the window
  placement, reports every `stream.state ended` exactly once (the engine gains
  `EngineConfig::owner_reports_end` and `EndReason::NetworkLost` for ICE failure), and audits
  `stream.refused`, `stream.prompt`, `stream.started`, `stream.resumed` and `stream.ended`. The
  tray shows the streaming state, the "Pixel 9 is viewing Deck.pptx in PowerPoint" toast has a
  Stop button, `host.state stream_available` and `capabilities.stream` turn on with the engine.
  The test host gains `--test-stream-app <gander-testwin>` (an in-memory `.gtw` catalogue entry;
  every other launch refused) and the stdin commands `lock`, `unlock` and `attended on|off|real`;
  `cargo xtask e2e-host` now covers 201, 204, `stream_busy`, `host_locked` (simulated lock, also
  ending a running session) and `host_unattended` against a real `gander-testwin` window.
- Stream input (WP-52): `gander_core::input` maps normalised picture coordinates onto the live
  window (DWM frame bounds by default, or the client area) and to `SendInput` absolute
  coordinates over the virtual desktop (unit-tested 0 px at 100/125/150/200 % on synthetic
  multi-monitor desktops, negative origins included), translates UI Events `code` values to scan
  codes, refuses desktop shortcuts (Windows key, Alt+Tab, Alt+Esc, Ctrl+Esc, Ctrl+Shift+Esc),
  turns `text` into `KEYEVENTF_UNICODE` events, decodes data-channel messages (keys and text only
  on the `control` channel), and decides pauses (`InputGate`: locked, fail closed > phone
  background > `focus_lost` > `local_user_active` for 2 s after local input). `InputSink` is the
  boundary the stream engine implements (`state_changed`, `refused`; `stream_state_event` builds
  `stream.state`). `gander_win::input::InputController` re-reads lock, foreground, local activity
  (`GetLastInputInfo` against its own injection ticks) and live geometry before every message,
  runs the pre-click check (`WindowFromPoint` + `GA_ROOT`, the target, its owned windows or its
  popup menu) and injects with `SendInput` (per-monitor v2 thread); foreground acquisition tries
  `SetForegroundWindow`, `AllowSetForegroundWindow`, `AttachThreadInput` and, opt-in, the Alt-key
  trick, and reports each step. `host.state` `attended` now ignores Gander's own injections
  (`local_idle_duration`). `gander-testwin` gains `typed?` and `--dpi-unaware`;
  `tests/input.rs` covers the locked refusal and live geometry at 150 % and 100 % (also a
  bitmap-scaled DPI-unaware window), plus ignored live tests for clicks, focus loss, local
  activity, covered windows, keys and text, and the foreground methods.
- Stream input wired to the engine (WP-52 on WP-50): `gander_stream::input::attach` installs the
  session's input handler, runs one worker thread per session that owns the injector, turns
  `focus_lost` and `local_user_active` into the engine's new input-only `PauseReason`s
  (`Session::set_input_paused`; `stream.state paused` while video keeps flowing), mirrors the
  engine's phone and network pauses into the gate, answers `{"t":"front"}` with the foreground
  procedure and `front.result`, and tells the phone `input.refused` with a reason code. Keys and
  text travel on `control` only (no sequencing layer). The loopback test viewer can send raw text
  on both channels and keeps every control text (`tests/input_link.rs`).
- Stream launch, window discovery and fit-to-phone (WP-51): `gander_core::launch` builds the
  launch command from a catalogue template (must start with `{exe}`), the handler's registered
  command or the isolated browser template (per-browser profile under
  `<data dir>\stream-browser\`), always with the policy-checked handler as the program and the
  file as one quoted argument; refused or unanswered `ask` decisions plan nothing. Discovery diffs
  `EnumWindows` snapshots against S0, matches the launched process tree, the file name in the
  title or the packaged app behind `ApplicationFrameWindow`, skips `MsoSplash` and untitled
  `Chrome_WidgetWin_0`, waits 400 ms for a second match, and answers found, pick (several, or
  any rule at the timeout) or timed out, with owned dialogs listed per candidate. Fit math gives
  one window pixel per phone pixel at the monitor's dpi, at least 640x480 logical (oriented like
  the phone), shrunk to the work area. `gander_win::launch` does the Win32 side
  (`CreateProcessW` without a shell, `IApplicationActivationManager` for packaged apps,
  `SetWindowPos`, `Get/SetWindowPlacement` restore, all per-monitor v2). `gander-testwin` gains
  `--splash`, `--reuse` and `--twin` scenario flags; `tests/discovery.rs` covers new process,
  re-used process via pipe, splash-then-main, two candidates and fit/restore at 150 % and 100 %.
- Stream engine (WP-50, `host/gander-stream`): the spike productionised as `StreamEngine` /
  `Session` (`start`, `stop`, `request_keyframe`, `stats`, input handler, `handle_client_event`).
  WGC capture on the encoder's adapter chosen by LUID, D3D11 video processor to NV12, Media
  Foundation hardware H.264 (NVIDIA rate changes at run time, Intel by re-creating the encoder),
  `timeBeginPeriod(1)` while a source runs, `NvOptimusEnablement` / `AmdPowerXpress...` exported
  by `gander-host`. webrtc-rs 0.21 track with H.264 constrained baseline level 5.0 (`42e032`, then
  `42e01f`) and `level-asymmetry-allowed=1`, playout-delay min = max = 0 on every packet, a
  `sendonly` transceiver, `input` (unordered, 0 retransmits) and `control` (ordered) data channels.
  A delay-based bandwidth estimator replaces GCC (encoded output under a 1.5 Mbit/s cap in about
  1.1-1.5 s with both a 200 ms and a 2 s bottleneck buffer, real encoder and synthetic source), the
  PLI/FIR interceptor, keyframes on PLI, reconnect and resume, a 450 ms repeat-last-frame keepalive
  (a static window gets a frame at least every 500 ms), battery cap, liveness/pause messages on the
  `control` channel, host-only ICE on the listener's addresses with one port each inside
  `[firewall] udp_ports` (refused with `stream_unavailable` when the range is exhausted), answers
  without candidates and trickled candidates, and the session-lock guard (ends the session within
  1 s, fail closed). `gander-host::stream` installs the engine as the `/v1/events` stream
  signalling. `gander-testwin` gains `freeze` / `animate` pipe commands (a static window for the
  keepalive test). Real-pipeline tests: `cargo test -p gander-stream --test pipeline -- --ignored
  --test-threads=1`.
- Installer, autostart and firewall rules (WP-1A, `installer/`): a per-user WiX v3 MSI definition
  (`installer/main.wxs`, `[package.metadata.wix]` in `gander-host`; no UAC to install; the MSI build
  itself is deferred until the owner installs the WiX Toolset and cargo-wix, exact commands in
  `installer/README.md`, signing documented as a human step). The Settings "start when I sign in"
  switch is now real: `TaskSchedulerAutostart` registers a Task Scheduler logon task for the
  current user (`installer/autostart-task.xml`, RunLevel LeastPrivilege, no time limit) through
  `schtasks /Create /XML`, behind a `TaskScheduler` trait with a fake for all tests and one
  `#[ignore]` live test; `gander-host --autostart on|off|status` runs the same code (the MSI uses
  it). Firewall: `firewall-rules.ps1` (Install, Remove, Plan; re-launches elevated; idempotent;
  rule group `Gander`), `firewall-common.ps1` and read-only `verify-rules.ps1`, all Windows
  PowerShell 5.1 compatible: inbound Allow for TCP (the listener port) and UDP (WebRTC range) from
  the tailnet CIDRs plus `[listener.generic] cidrs`, Private and Domain profiles (Public only with
  `[firewall] allow_public_profile`), and a hard refusal of RemoteAddress Any, `/0` and anything
  broader than a private network. New `[firewall]` section in `config.toml` (`udp_ports`, default
  `50000-50099`; `allow_public_profile`). The release build of `gander-host` is now a GUI-subsystem
  program that keeps redirected output, attaches to a parent console, and otherwise logs to
  `%LOCALAPPDATA%/Gander/logs/host.log` (`gander_host::diagnostics`). New xtasks: `notices`
  (THIRD-PARTY-NOTICES.txt from `cargo metadata`, including the egui font OFL-1.1/Ubuntu-font-1.0
  and Boost texts, plus the licence RTF), `installer-check` (WiX source, task XML, PowerShell
  parse under 5.1 and 7 plus a pure self-test, notices; `--binary` checks the release host) and
  `installer-build`; `test-all` runs `installer-check`.
- Flaky Windows tests fixed (stabilisation, not a WP). `gander-win` lib tests crashed about 1 run in
  15 with `STATUS_ACCESS_VIOLATION`: `AssocQueryStringW` (handler lookup for the Stream policy and
  the shell-thumbnail check) was called from threads with no COM apartment, so its WinRT activations
  ran in the implicit MTA; when that MTA was torn down COM unloaded the servers the shell still
  held, and the next query executed code in an unloaded DLL. The new crate-private `com::ComScope`
  (`host/gander-win/src/com.rs`) joins the thread to the MTA per query and pins the MTA for the life
  of the process (`CoIncrementMTAUsage`). Also fixed while looping: a watch callback could still run
  after its `WatchGuard` was dropped (the drop now waits for a callback in flight), the LibreOffice
  job kill did not wait for the processes to exit so the scratch folder could leak, and three tests
  were timing- or pid-reuse-sensitive. Office COM: the quit deadline now starts before
  `Close`/`Quit` (under load `Quit` blocked for 60 s after a 0.5 s render, so the watchdog fired on
  a finished job); the worker's job and watchdog now race for the exit through one claim, so a
  watchdog that killed Office mid-call is reported as a timeout (exit 3) and not as `0x800706BE`
  (exit 4); an activation the worker's watchdog interrupts is now swept by `emergency_cleanup`
  (`procs::sweep_automation`), an activation that fails at the RPC layer (`0x800706BE` and kin: a
  just-quit instance still registered) is retried once after its strays are stopped, and the
  `office_com` tests hold a session-wide named mutex (serial across processes and worktrees, not
  just inside one binary) and a drop guard that stops every automation instance started during the
  test (never one without the automation switch), wait for a quitting instance before deciding to
  skip, print a `SKIPPED` line naming whose instance is running, and use a test-only worker budget
  (the product's 30 s Office timeout and the plan's 30 s Verify assertion are unchanged).
- Host tray and settings UI (WP-18, `host/gander-host/src/ui`, cargo feature `ui`, on by default):
  a `tray-icon` + `eframe` app with the tray menu (Open, Pause listener 10 min, Kill switch, Quit),
  four tray states (idle ring, connected dot, streaming play, paused bars) and the windows Shares
  (folder picker, name, per-device List/Preview/Fetch/Stream, show hidden, hidden patterns, show
  path; edits are drafts until Save and a new share allows nobody), Devices (identity, last seen,
  address, two-step Revoke), Add a device (QR code, address/port/MagicDNS for manual pairing, the
  six-digit code, Allow/Deny, failed-attempt count; the pairing window exists exactly while this
  window is open), Activity (audit tail with filter), Network (adapter, interface, bound sockets,
  relay path per device, firewall Block rule and Shields Up self-check) and Settings (port, cache
  limit and purge, autostart switch). Toasts for pairing requests and session starts. The UI talks
  to the host through the `HostController` trait (`LiveController` for the real host,
  `DemoController` for tests and the smoke run). `gander-host --ui-smoke` renders every window
  offscreen with a CPU rasteriser to `docs/specs/assets/ui/` (no screen capture) and then opens
  each window and the tray for real; `--no-ui` runs headless, as does `--test-approve`.
  Host plumbing: `Server::handle()` (`ServerHandle`), `ListenerPause`/`PausablePlan`,
  `PairingService::audit()`, `[cache] cap_mib` in `config.toml` (default
  2048, read at start), audit kinds for shares, pause and settings. A share edit in the UI goes
  through `ApiState::set_config`, the same path as the test hook. `deny.toml` gains three
  per-crate licence exceptions (egui's bundled fonts, `clipboard-win`, `error-code`) and four
  reviewed "unmaintained" advisory ignores. Autostart is a stub until WP-1A.
- Browse and Fetch API (WP-14, `gander-host::api`): `GET /v1/me` (device, host with `os_version`,
  network, capabilities, limits), `/v1/shares`, `/list` (cursor, sort, order, kinds, ext; weak ETag
  over the whole listing with `If-None-Match` -> 304), `/stat` (`meta=1`: image header sniff, else
  the WP-16 worker `Info` op), `/search` (bounded breadth-first walk, 2 s, `partial`, resumable
  cursor), `/v1/recent` (top 3 levels or 20,000 entries per share, cached 60 s), `/file` (GET/HEAD,
  single `Range`, `If-Range`/`If-Match` -> 412 `file_changed`, multipart -> 416, strong ETag,
  `Content-Disposition`, streamed from the resolved handle), `/hash` (blake3 and sha256, cached per
  ETag, 503 `generating` while a large file is hashed), `/thumb` (WP-15), `/preview/info`,
  `/preview`, `/preview/text` (WP-16, adds `X-Gander-Text-Next`) and `POST /v1/stream` (WP-19
  policy, then `stream_unavailable`). `host_routes` is the single route assembly. Queries are
  percent-decoded exactly once (`+` stays a plus); refusals, fetches, hashes and stream requests
  are audited. `ThumbQuery` gains `priority=visible|prefetch`. Integration tests run against a
  generated tree (10,000-file directory, Unicode names, hidden files, a junction); `/list` of
  10,000 entries measured at 25 ms (first) / 14 ms (warm) in release.
- Events channel (WP-17): `GET /v1/events` WebSocket (bearer auth like every request) sends `hello`
  and the current `host.state`, then pushes `host.state` changes, `share.changed`, `shares.updated`,
  `device.revoked` (then closes, within 1 s of a revoke) and `pong`; WebSocket ping every 20 s, drop
  after two missed, close on the kill switch, at most 4 sockets per device. `stream.*` client
  messages are answered with an additive `error { code: stream_unavailable, message, session }`
  event until Phase 2 (`Events::send_to` and `StreamSignalling` are the Phase 2 hooks). `host.state`
  comes from `gander_win::session`: lock state from `WTSRegisterSessionNotification` on a
  message-only window (initial `WTSQuerySessionInformation` after registering, 15 s re-query, fail
  closed: unknown or disconnected counts as locked; the capture spike showed Windows keeps
  delivering window frames while locked, so the host enforces the rule itself), `attended` from
  `GetLastInputInfo` against `stream.idle_prompt_seconds`, `on_battery` from `GetSystemPowerStatus`.
  `share.changed` comes from `gander_win::watch` (one I/O completion port and thread,
  `ReadDirectoryChangesW` per directory opened relative to the resolved directory handle) for
  directories `/list` reported through `WatchRegistry::touch_armed` / `touch` within 10 min (cap
  64), coalesced in a 500 ms window, suppressed for hidden and always-omitted names, delivered only
  to devices holding `list` on the share. Integration tests cover `share.changed` within 2 s of
  writing a file, revocation closing the socket, the kill switch, heartbeat drops and the permission
  filter.
- Pairing, tokens and audit log (WP-13): `gander-core::pairing` holds the SAS derivation (DER SPKI
  and raw nonces, 20 bits mod 10^6; vectors in `protocol/test-vectors/sas.json`, generated by an
  independent Python implementation), token hashing with a constant-time lookup, the
  `gander://pair` QR payload and the pairing window state machine (5 min window, 5 failures per
  source then 429, one pending request, 2 min pending and collection timeouts). `gander-host`
  serves `POST /v1/pair`, `GET /v1/pair/{id}` and `POST /v1/token/rotate`, replaces `HelloOnly`
  with `TokenAuthenticator` (401 token_missing/invalid/revoked, Tailscale network binding with 403
  `network_identity_mismatch`), keeps devices in `devices.toml` (hash only, revoked kept 30 days),
  captures the WhoIs identity at approval, broadcasts `DeviceEvent::Revoked` and closes the
  device's connections through a new per-connection `ConnHandle`, and writes
  `logs/audit.jsonl` (10 MiB x 5, redaction of secret keys and token-shaped text). The binary's
  `--test-approve` hook needs the `test-hooks` feature and binds loopback only. Integration tests
  cover flows A and B over loopback TLS, a MITM relay giving a different SAS, 429 on the 6th
  attempt, 404 while closed, rotation, identity mismatch with a fake WhoIs and revocation closing
  a WebSocket within 1 s.
- Previews (WP-16): `gander_win::preview::PreviewService` is the transport-independent core of
  `/preview/info`, `/preview` and `/preview/text` for WP-14 to route (`info`, `page`, `text`,
  typed `PreviewError` with `http_status()`/`to_body()`, `503 generating` with `retry_after_ms`,
  `estimated_ms` from measured renderer timings). New worker ops `Page`, `Info` and `ExportPdf`:
  images and RAW at the requested width (orientation-aware, never upscaled), PDF pages through
  `Windows.Data.Pdf` (a probe measures the renderer's output scale so pages are exactly as wide
  as asked), video posters, and presentation metadata from the package. Office rendering: Office
  COM automation in the worker (PowerPoint `Slides(n).Export`; Word and Excel
  `ExportAsFixedFormat` to a cached PDF whose pages go through the PDF renderer) on a hidden
  instance of its own, never attaching to or quitting an Office the owner is running (PowerPoint
  is refused when any instance exists; for Word and Excel a missing new process means the
  worker attached and lets go), on a private copy of the document with macros force-disabled,
  quit on drop, killed on timeout (the worker's watchdog, the announced pid, and a host-side
  sweep of automation-launched Office processes that started during the job). LibreOffice is
  detected (registry, known folders, `PATH`) and used for conversion when Office is absent;
  with neither, `preview` is `none` and page 1 of a failed Office render falls back to the
  embedded thumbnail. Text previews detect BOM, BOM-less UTF-16, UTF-8 and Windows-1252, sniff
  binary files (415), and are offset-addressed in decoded UTF-8 bytes. Preview queue: 1 render
  per device, 2 overall, de-duplicated, stale jobs dropped. The preview cache reuses the
  thumbnail cache's LRU (`ThumbCache::open_in`, named keys) under `previews/`.
- Path resolution and listing (WP-11): `gander-core::path` validates protocol paths (steps 1-4:
  empty/dot segments, depth and length limits, invalid characters, trailing dot/space, reserved
  DOS names, invalid UTF-8), holds the reparse-tag policy, share `hidden_patterns` globs and the
  listing filter/sort/paging with an opaque base64url cursor. `gander-win::path::ShareRoot` walks
  each segment with `NtCreateFile` relative to the parent handle (`FILE_OPEN_REPARSE_POINT`),
  refuses junctions/symlinks and 8.3 aliases, re-checks the final handle against the canonical
  root (step 7) and lists directories through the handle. Tests run every
  `protocol/test-vectors/paths.json` vector (privileged fixtures print `SKIPPED`), a broken
  string-join resolver caught by step 7, and proptest fuzz invariants.
- Stream policy engine (WP-19): `gander_core::policy` implements the launch policy of the
  stream-launch spec (hard-refused final extensions, never list and `System32` rule, catalogue
  match by executable path or package family, `allowed | refused | ask` with the decision path,
  browser detection with the isolated-window launch, owner approvals that update `apps.toml`),
  `ListingPolicy` for the `stream` field of listing entries, and `handle_stream_request`, which
  validates share, permission, viewport and policy and then answers `stream_unavailable` (503)
  until Phase 2. `gander_win::assoc` resolves handlers with `AssocQueryStringW` (packaged apps by
  `AppUserModelID`) and reads Authenticode signatures read-only with `WinVerifyTrust` (embedded,
  then catalogue). New error code `stream_unavailable` in `ErrorCode` and `openapi.yaml`; vectors
  in `protocol/test-vectors/policy.json`.
- Listener, TLS, trust adapters, firewall check (WP-12): host identity (ECDSA P-256 key,
  DPAPI-protected `host.key` with owner-only ACL, self-signed cert re-issued from the key, host id =
  base64url SHA-256 of the SPKI); rustls server with the `ring` provider, TLS 1.3 only; listener
  plan from the trust adapter (`gander_core::net::plan`: tailscale by adapter GUID/description and
  ranges, generic by interface/CIDR, never a wildcard, link-local excluded, proptest over random
  interface tables); exclusive binding (`SO_EXCLUSIVEADDRUSE`), re-plan on
  `NotifyUnicastIpAddressChange` and every 30 s; WhoIs over the LocalAPI pipe (identification
  QoS, per WP-46) with CLI fallback and a 60 s cache; `status` relay classification using
  `Online`/`Active`; request gate (browser-marker 403, `Host` 400, pluggable authenticator,
  per-device concurrency limit with `Retry-After`, protocol headers); read-only firewall
  self-check (Block rules naming the exe, Shields Up from prefs). Routes plug in as axum
  `Router`s via `gander_host::server::Server::start`.
- Render worker and thumbnails (WP-15): `gander-render.exe` runs one job per process from a JSON
  job on stdin (a read-only file handle duplicated into the suspended worker, never a path),
  writes WebP/JPEG to stdout and exits 0/1/2/3/4. The host spawner
  (`gander_win::render::worker::run_job`) uses a job object (512 MiB, 20 s CPU, one process,
  below-normal priority, kill on close, UI limits), an explicit inherited-handle list, a
  low-integrity token, and host-side wall-clock and CPU-time polling. Renderers: WIC images
  (EXIF orientation, ICC to sRGB, downscaled decode, 300 MP guard) with an `image` crate
  fallback; RAW embedded previews (TIFF/IFD, RAF, CR3); PDF page 1 via `Windows.Data.Pdf`;
  Office/ODF embedded thumbnails (JPEG/PNG/EMF); shell `IShellItemImageFactory` for video,
  audio and registered providers with icon-only results refused. `gander_win::thumbs`: content
  identity cache (redb index, LRU, 2 GiB cap, evict 95 % to 80 %), render queue (concurrency 2,
  visible first, de-duplication, `retry_after_ms` = 200 ms x position), and the transport-
  independent `/thumb` service for WP-14 to route.
- Core types, config and protocol schema (WP-10): `gander-core` protocol v1 DTOs for every
  request, response, WebSocket event and input message (`protocol::`), the `ErrorCode` enum with
  HTTP statuses (`error::`), and the `config.toml` / `devices.toml` / `apps.toml` model with
  versioning, unknown-key rejection, validation (no wildcard CIDRs, deny-by-default grants) and
  load/save through a `SecureFileStore` trait (`config::`). `gander-win::config_store` implements
  it on Windows: files and the config directory are created with a protected owner-only DACL and
  replaced atomically. Hand-written `protocol/openapi.yaml`; the `protocol_examples_roundtrip`
  test validates every example against its schema and round-trips it through the Rust types.

### Client (Android)

- Deep-zoom tiles in the pages and image viewers (WP-67): once the zoom passes about 1.5x the base
  page (and the host's top level is sharper than the base picture) the viewers load the visible
  512 px tiles of the pyramid level that is sharp enough, draw them inside the zoomed layer over
  the base page, and cancel a tile's request when it leaves the viewport; the base page stays as
  the placeholder and a tile failure is silent. Tiles are Coil requests (`PreviewTileRef`) keyed by
  host, share, path, `mtime#size`, page, level, x and y, cached in memory and in the previews
  disk cache, loaded through the same per-host scheduler and retry policy as pages. Geometry
  (`TilePyramid`) is checked against `protocol/test-vectors/tiles.json`; level choice and the
  visible tile set (`DeepZoom`) are JVM-tested. The image viewer asks `preview/info` once after
  the picture has loaded; the pages viewer takes `tile_pages` from the info it already has (and
  from the re-fetch after the first render for Word and Excel). While tiles are available the
  pinch limit rises from 5x to natural resolution (capped at 12x). `PreviewInfo` carries
  `tileSize`, `tileLevels` and `tilePages`.

- Search inside files (WP-66): the search screen shows a "Search inside files" chip when the share
  advertises `search: "indexed"` (`ShareInfo.search`, new optional DTO field); turning it on
  re-runs the search with `scope=content`, and a cursor continues the mode it was made with. When
  the computer answers with its walk anyway (`via: "walk"`, for example while its search service is
  off) a note says only file names were searched. Off for every share the walk serves and after
  closing the search. `ProtocolDtoTest` covers the new openapi examples (`search` on shares, `via`
  on search results); view-model, repository and instrumented tests cover the switch.
- Files-app integration (WP-60): `GanderDocumentsProvider` (`fyi.arlo.gander.documents`,
  authority `<applicationId>.documents`, exported behind `MANAGE_DOCUMENTS`) makes every paired
  computer that has a token and was reached once (or has stored shares) a read-only SAF root of
  the system Files app and every document picker; shares and folders are documents. Document ids
  are `g1:<host>[:<share>:<path>]`, each part base64url, decoded strictly (no empty, `.` or `..`
  segment), built from host id, share id and path only, never the token. Listings come from the
  stored snapshots at once and refresh in the background (`EXTRA_LOADING`, then `notifyChange`;
  pages followed up to 2000 entries; not refreshed again for 30 s); offline shows the snapshot with
  an `EXTRA_INFO` note, a failure `EXTRA_ERROR`. Thumbnails go through the shared `ThumbLoader` at
  `priority=prefetch`. No document or root advertises write, delete, rename, move or create, and
  `openDocument` refuses every mode but `r`. Opening never touches the network beyond one cached
  `stat` for a document that was never listed: a saved copy of the current version is returned as
  a real fd (`OfflineCachedFileLookup.currentCopy`), anything else as
  `StorageManager.openProxyFileDescriptor` on a handler thread of its own per fd. Behind it,
  `ReadAheadCache` (pure Kotlin): the first read after a jump fetches exactly the requested range,
  a stream that continues (at most 64 KiB past its end) grows 64 KiB to 1 MiB, prefetches on a
  worker once continued twice, up to 4 streams in 4 MiB per fd; each read fails with `EIO` after
  20 s; the `CancellationSignal` cancels the fd. `HostRangeFetcher` sends `Range: bytes=a-b` and,
  after the first answer, `If-Range` with the ETag; 412, a 200 to an `If-Range` request, a new ETag
  or a different total size fail the read and every later one on that fd with `EIO` rather than
  mixing versions. App lock: while it is engaged (also in a process with no activity, and after the
  background timeout before the app returns: `AppLock.hidesContent`) the only root is "Unlock
  Gander to browse" and nothing opens; a host that answers `token_revoked`/`token_invalid` drops
  out of the roots. Settings > Opening files > "Show computers in the Files app" (default on;
  off returns no roots). Debug builds log per-fd counts only (`DebugLog.note`). Tests: JVM
  `DocumentIdsTest`, `ReadAheadCacheTest` (spike patterns: copy, two demux readers, random preads,
  seeks, timeouts, cancel, file changed), `HostRangeFetcherTest` (MockWebServer), `AppLockTest`,
  settings; instrumented `FilesAppProviderFixtureTest` (in `cargo xtask e2e-android`, which now
  passes `gander.fixture.large_pattern=e2e-android-v1`) and a Settings switch test. Measured on the
  `gander` AVD (API 36) against the e2e host over `10.0.2.2`, 52,429,200-byte fixture, every byte
  compared: sequential 1 MiB `read()` 401 kernel reads, 54 requests, over-fetch 1.000, 1.6 s, 2 MiB
  resident; 200 x 4 KiB + 50 x 64 KiB random `pread` 255 reads, 254 requests, over-fetch 1.078;
  player-like (two readers 2 MiB apart, 4 to 20 KiB reads, 8 to 20 KiB gaps, one seek) 1,544
  reads in 57 requests, 4 MiB resident, 2.08x of the bytes read (the skipped gaps are fetched with
  each block). `openFileDescriptor` returned in 6 to 26 ms. In an earlier run the kernel asked for
  about 440 KiB of the sequential file twice on one fd (answered from the cache). Not measured:
  real tailnet latency, ExoPlayer/VLC, OEM Files apps, the Files app UI itself (DocumentsUI was not
  driven), thumbnails through DocumentsUI.

- Stream sound (WP-55): the host's Opus track plays through libwebrtc's Java audio device module
  set up for media (`USAGE_MEDIA`, stereo out), and the session bar has a mute button while the
  session carries sound. Mute silences the track at once and sends `{"t":"mute","on":true}` so the
  host stops capturing; it holds across a reconnect. Unit tests for the wire shapes and the mute
  flow.
- Stream viewer: a `focus_lost` pause banner offers **Bring to front** (`{"t":"front"}` on
  `control`) and shows the host's `front.result` ("did not bring the window forward" with a
  retry). When `focus_lost` arrives within 10 s of the control channel opening (the host's own
  attempt failed) the viewer asks once by itself, per connection; later pauses are left to the
  user.
- Download folder as zip (WP-68): "Download folder as zip" in the open folder's overflow menu,
  offered only when the host advertises `capabilities.fetch.zip` and the share allows `fetch`. It
  asks `GET /v1/zip?dry_run=1`, shows the item count and size (a warning for cloud-only files, a
  note for skipped links, the host's own sentence for `413 too_large`) and only Download queues the
  zip. The zip is a fetch-engine job (key `zip:<folder>`, so no table change) with no `Range` and no
  verification: a broken connection starts over from zero. It then appears in Downloads with Save to
  device (MediaStore) like any fetched file. DTOs `ZipPlan` and `ZipCapability`
  (`ProtocolDtoTest` covers the new examples), `FolderZipTest` (dry run, no Range even after a
  dropped connection, no `/hash`, `too_large`) and `ZipFolderTest` (menu and dialog states).
- Clipboard text in the stream viewer (WP-56): the keyboard bar shows "Paste to computer" (sends
  the phone's clipboard text) and "Copy from computer" (asks for the computer's clipboard text and
  puts it on the phone's clipboard, marked sensitive on Android 13+) only for the directions the
  host advertises in `capabilities.stream.clipboard`. Text over 64 KiB or empty is not sent, one
  request of each kind at a time, a 10 s wait for the answer, one short message per action
  (never the text), and a `clipboard` message the phone did not ask for is dropped.
- UI redesign, phase 2 (every screen rebuilt to `docs/design/mockups/index.html`, behaviour and
  ViewModels unchanged): Computers as full-bleed host blocks with status dot and word, relay chip
  and sentence, the "Removed on the computer" state with Pair again / Forget; the Add a computer
  flow (chooser panels, immersive scanner with the orange reticle, address entry, both identities
  and the boxed code, success and failure result screens); Shares with crossed-out permission
  chips; the browser (crumbs, Files / Recent, sort and kind chips with a sort-and-filter sheet,
  skeleton rows, offline banner, grid cards, selection bar); the file sheet with action panels,
  the work rail and full-contrast reasons; dark immersive Pages / Image / Video viewers and the
  text viewer; Downloads as a bottom-navigation screen (was a sheet) with Open with / Share / Save
  to device / Keep offline; the mobile-data dialog; Storage with a three-part meter; Settings;
  App lock with the Lens mark; the stream session bar, banners, window picker and key-cap keyboard
  bar. Tablets (expanded width): navigation rail, a 440 dp folder pane beside an always-visible
  file detail pane (folder summary when nothing is chosen), one-row stream keyboard bar.
  Test tags added: `browser-fetch-selected`, `browser-sort-sheet`, `file-detail-pane`,
  `shell-*`; `stream-mode-toggle` now sits on the inactive Direct / Trackpad segment.
- UI redesign, phase 1 (design system, `docs/design/2026-11-02-ui-redesign.md`): the Gander
  tokens as light and dark `ColorScheme`s plus a `GanderColors` CompositionLocal
  (`GanderTheme.colors.warn`), the M3 type scale with a mono `sas` style, shapes and spacing;
  dynamic colour off by default (owner decision). The Lens mark as an `ImageVector` drawn from
  `brand/gander-lens.svg`. Shared components in `ui/components`: work rail, status dot and LIVE
  indicator, banners (info, warn, bad, ok, live), chips (including crossed-out "not allowed"),
  action panels (default and unavailable states), the pairing code (read digit by digit) and
  identity pair, progress bar (static with reduced motion), empty and result states, keyboard keys
  (sticky modifiers are toggles), top bar, list rows and buttons. App shell: bottom navigation
  Computers / Downloads / Settings on phones; a navigation rail with the Lens mark, and a 600 dp
  reading width, on expanded widths (`material3-window-size-class`). The window background uses
  the `bg` token. `ComponentsTest` (instrumented), `SasSpokenFormTest` and `ShellChromeTest` (JVM).
- Lens launcher icon (client): the placeholder "G" is replaced by the Gander lens: an adaptive icon
  (paper lens and orange beak on the slate background colour, inside the 66 dp safe zone), a
  monochrome layer for Android 13 themed icons, and `ic_stat_gander`, a white 24 dp silhouette now
  used by the fetch progress, result and paused notifications (there are no stream notifications
  yet; failed fetches are told apart by their text, no longer by the system error icon). No round
  icon: minSdk is 26, so every launcher masks the adaptive icon itself.
- Device-test fixes (an Android 13 tablet, against the real host, 2026-11-02). Pairing
  no longer ends on "Pairing failed." after it worked: the pairing connections were closed on the
  main thread (`NetworkOnMainThreadException` from TLS close_notify) after the token was stored;
  they now close on `Dispatchers.IO`, and any unexpected exception maps to a kind (`APP_ERROR`
  with the class name only, or `UNREACHABLE` / `INCOMPATIBLE` / `STORAGE`). A phone removed on the
  computer shows "Removed on the computer" with Pair again and Forget instead of a red error. The
  file sheet says "Previews are unavailable on <computer>" when the host reports
  `previews_unavailable`. The fetch panel has "Save to device": a copy in `Download/Gander`
  (MediaStore, Android 10+; a save-as picker on 8 and 9), since a fetched file otherwise stays in
  app-private storage and never shows up in Files or Downloads.

- Stream viewer fixes from its first emulator run (`StreamViewerTest`, after WP-54): the gesture
  timers now run on the pointer events' own clock (`GestureTimer`), not `SystemClock`, so a tap
  is no longer read as a long press (right click) when the two time bases differ; and the end
  dialog's "Keep streaming" no longer sits over the right half of "Close <app>" (all three choices
  are one column). Three tests that drove the screen wrongly were fixed (keyboard-bar keys are
  scrolled into view, the first-size test starts from Preparing) and the live-phase resize wait
  and the dialog layout have tests of their own.
- Android stream viewer (WP-54, `client/android`): Stream on the file sheet (and "Stream instead" in
  the cellular dialog) opens the viewer. `StreamSessionController` opens its own `/v1/events` socket
  first, asks `GET /me` (stream enabled, H.264 offered by the host and decodable on the phone,
  relayed path: a warning before anything starts), requests `POST /stream` (h264, 8 Mbit/s ceiling,
  the video area as viewport) and answers the host's offer with libwebrtc (`org.jitsi:webrtc`,
  MediaCodec H.264 only) receive-only, trickling its candidates after the answer (not waiting for
  gathering) and taking the host's trickled ones; an `error host_locked` before `ended` is told
  apart from a generic error (`ServerEvent.Error`, new DTO). Liveness on the host's `control`
  channel: ping every 1 s, a host quiet for more than 5 s is "reconnecting", `pause`/`resume` plus
  `stream.pause`/`stream.resume` on `onStop`/return (not on rotation), a failed link is renegotiated
  with `POST /stream` + `resume` and given up after the host's 120 s. The picture is a
  `SurfaceViewRenderer` laid out at its aspect-fit rectangle with pinch zoom and pan kept locally
  until reset (three-finger drag also pans). Direct touch (tap = click, long press = right click,
  two-finger drag = scroll, tap then hold-drag = drag) and Trackpad (one finger moves the viewer's
  own pointer, tap = click, two-finger tap = right click, two-finger drag = scroll, tap-drag)
  remembered per host; normalised points account for letterboxing and zoom, and a touch on a bar is
  not a touch on the window. Moves and scroll go on the lossy `input` channel, button presses, keys
  and text on the reliable `control` channel. Keyboard bar (sticky Ctrl/Alt/Shift, Esc, Tab, arrows,
  Fn row, Ctrl+Z/Y, Ctrl+S, Enter, Backspace, Delete), local text box sending `text`, an
  on-screen-keyboard button typing live; state banner for
  requested/approving/launching/pick/connecting/paused (with the reason)/backgrounded/ reconnecting;
  end dialog "leave the app open / close it" (`DELETE ?close_app=`); "Fetch the saved file" when
  `stat` shows a size or time different from the sheet's; a refused or unavailable stream is
  reported to the file sheet through `ActionRefusals`. JVM tests: wire shapes (pinned against the
  host's `control.rs`), geometry, the whole gesture map, keyboard bar, the liveness and pause state
  machine and the session controller against fakes. `StreamViewerTest` (Compose, chrome and
  gestures) and `StreamViewerFixtureTest` (real stream from the host's testwin, tap changes the box
  colour; arguments `gander.stream.share`, `gander.stream.path`, `gander.stream.box_x`,
  `gander.stream.box_y` beside the `gander.host.*` ones) compile and skip until WP-53 provides `POST
  /v1/stream`; running them is deferred to WP-53/57.
- Android cache, offline files, settings, app lock and host details (WP-28, `client/android`):
  fetched files are now kept under a cap (default 2 GiB, 512 MiB to 10 GiB in Settings) by an LRU
  rule: least recently used first (opening or sharing a copy counts as use), files with Keep offline
  are never evicted even when they alone exceed the cap, and a copy used in the last 10 minutes is
  held back so one just handed to another app is not deleted under it; it runs by itself whenever a
  fetch finishes or the cap changes. The Storage screen shows usage against the cap per computer,
  opens any saved copy without the computer, toggles Keep offline, deletes, clears everything not
  kept, clears the thumbnail and preview caches, and is the permanent entry point to the fetch list.
  Settings (one DataStore file, saved as you tap): the cellular warning threshold (shared by the
  fetch dialog and the file sheet's rule table), download verification, the cap, remembered default
  actions per file type with reset, the Stream-first type list, app lock, diagnostics export and the
  list of paired computers. App lock is `BiometricPrompt` (`androidx.biometric` 1.4.0-alpha05, the
  newest line that compiles against compileSdk 36) with the screen lock as fallback: locked at
  start and after 0, 1, 5 or 15 minutes in the background, nothing behind it is composed until the
  first unlock, `FLAG_SECURE` while locked, the recents thumbnail hidden while the lock is on
  (Android 13+), and Settings asks for the device credential to turn the lock on or off. Host
  details show the certificate fingerprint, addresses and "paired as", replace the access token
  (`POST /token/rotate`; the new token is stored even if the screen closes mid-call) and forget the
  computer, which now also stops its downloads and deletes its fetched files, thumbnails, previews
  and remembered sort order. Export diagnostics writes a plain-text report to a share sheet through
  its own `FileProvider`: tokens, pairing secrets, file names and paths, host and device names and
  logins never appear (names become per-export hashes, addresses are masked, host ids are kept), and
  the finished text goes through a second redaction pass. JVM tests cover eviction (order, pinned,
  grace, race with Keep offline, trigger and grace expiry on virtual time), the settings
  repository, the redactor and report with planted secrets, the lock's state machine, forgetting,
  token rotation and the three view models; the Compose tests (settings persistence on the real
  DataStore file, Storage, host details, lock screen) compile only until WP-29.
- Android pairing screens (WP-22, `client/android`): Add host with QR scan (CameraX + ZXing) and
  manual address entry, the six-digit code derived on the phone from the certificate it saw
  (`protocol/test-vectors/sas.json` is read by the unit test), approval wait with polling, and
  success storing host, pin and token. Flow A pins the handshake to the code's host id before
  sending the secret; flow B trusts the first contact for `GET /v1/host` only and pins everything
  after it. The host's own code is cross-checked, never shown, and a mismatch stops pairing.
  Tokens now live in `KeystoreTokenStore` (AES-256-GCM under an Android Keystore key, host id as
  associated data, DataStore file, no deprecated `EncryptedSharedPreferences`), replacing the
  in-memory placeholder. `FLAG_SECURE` is set while the camera, the code in flight or the code is
  visible; copy carries the "if someone told you to do this, stop" warning. `ObservingTrustManager`
  gained an optional expected pin. The instrumented pairing test against the real host
  (`--test-approve`) compiles; WP-29 runs it with the host port and id as instrumentation arguments.
- Android fetch engine and open-with (WP-27, `client/android`): Fetch on the file sheet and the
  browser's multi-select queue downloads (2 files per host, one sequential stream each) whose state
  lives in Room (`fetch_jobs`, `cached_files`; database version 2 by auto-migration). Downloads
  resume with `Range` + `If-Range` after a dropped connection, a pause or a dead process; `412
  file_changed` (or a changed ETag) starts over from zero and the panel says so; transient failures
  back off and wait for the network. Finished files are checked against `/hash` (pure-Kotlin BLAKE3
  verified against the official test vectors, SHA-256 fallback; on for files from 50 MiB by
  default): a mismatch deletes the copy and offers Retry. A foreground service of type `dataSync`
  shows progress and results as notifications, handles `onTimeout` (API 34/35) by pausing every
  job, and the next launch resumes them. Files land in `filesDir/fetched/` and leave the app only
  through a `FileProvider` with a read grant: Open with (`ACTION_VIEW`, system resolver), Share
  (`ACTION_SEND` chooser), Keep offline (pin, exempt from WP-28's eviction). Fetches of 50 MiB or
  more on a metered network ask first; a current saved copy opens without fetching, and the file
  sheet now shows it. JVM tests (MockWebServer over pinned TLS) cover resume, 412 restart,
  verification mismatch and 503 polling, refusals, offline waiting, pause/resume and the per-host
  limit; the 50 MiB host fixture test with a forced reconnect compiles and runs in WP-29.
- Android preview viewers (WP-26, `client/android`): Preview from the file sheet now opens a viewer
  chosen by the entry's preview kind. **Pages** (PDF, Office): a horizontal pager of page images at
  the screen's pixel width (clamped to the host's `preview_max_width`), pinch zoom with double tap,
  a page counter, and the next page prefetched once the visible one has loaded (the previous page
  too, nearest first; requests that leave the window are cancelled). A Word or Excel document shows
  page 1 until the host, which learns the count from its first render, reports it. **Image**: the
  same page request for one picture with zoom and "View original (Fetch)". **Text**: monospace, the
  encoding the host detected (`X-Gander-Text-Encoding`, shown as "UTF-16 LE, shown as UTF-8" when
  converted), read in 128 KiB slices that follow `X-Gander-Text-Next` (or the bytes received when
  the header is absent), loaded when the list reaches its end or with "Load more", capped at 16 MiB
  in memory. **Video**: the poster frame first, ExoPlayer only after the user taps play, reading
  `/file` through `OkHttpDataSource` on the host's pinned `transfer` client (Range for every open
  and seek; the token is a header added by the client's interceptor, never in the URL). Page images
  are Coil requests on the app's one loader with their own 256 MiB disk cache, keyed by host, share,
  file version (mtime and size), page and width, never by token; Office pages are kept off disk
  because the host may answer page 1 with a low-fidelity thumbnail under the same URL before the
  real render. `503 generating` is retried for up to 90 s (the host's `retry_after_ms`, clamped
  0.25-3 s) instead of three times, since a cold Office render takes 10-20 s; `preview/info` is
  retried the same way. A preview the host refuses for good (415, 413, 403, 404) is reported to the
  file sheet through `ActionRefusals` (outages and busy answers are not), and a viewer that loads
  clears it. JVM tests cover the page window and prefetch, retries, the disk cache, text paging and
  encoding, playback error mapping and zoom arithmetic; the Compose tests and the host fixture test
  (PDF page 1, 3 s of video, text slices) compile only until WP-29.
- Android file sheet and default-action rules (WP-25, `client/android`): tapping a file opens a
  bottom sheet with name, size, dates, flags, the host's `stat?meta=1` metadata (image, video, PDF,
  audio, Office) and the three actions Preview / Fetch / Stream, each with a one-line cost hint and,
  when off, the reason from the share's permissions, the host's capabilities, `host.state` or a
  protocol error code ("Preview: no renderer for .blend on studio-pc. Try Stream.", "Stream:
  studio-pc is locked"). `ActionRules` (pure Kotlin) is the spec's rule table: stream-only types,
  pdf/image/text/video/audio previews, phone handler with the 25 MiB metered threshold, cellular
  warning from 50 MiB, a remembered choice per extension (DataStore) that beats the table, and a
  default that is never a disabled action. Metered/unmetered comes from `ConnectivityManager` behind
  `NetworkStateMonitor`; the phone-handler check from `PackageManager` behind `PhoneHandlerLookup`
  (adds a `<queries>` entry). `GanderNavHost` gains `onPreview`/`onFetch`/`onStream` hooks for
  WP-26/27/54 (a "not available yet" dialog until then) and `onOpenFile` is gone; those screens tell
  the sheet why an action was refused through `AppGraph.actionRefusals`. JVM tests cover the rule
  table (metered/unmetered, size thresholds, stream-only types, missing capability, permissions,
  offline), the ViewModel, the preferences and formatting; Compose tests compile only until WP-29.
- Android client: the `stream_unavailable` error code (503, `POST /stream` before stream mode
  exists), added to `protocol/openapi.yaml` by WP-19, is now an `ErrorCode` and a
  `GanderError.Host.StreamUnavailable`; `ProtocolDtoTest` had been failing on the drift.
- Android thumbnails (WP-24, `client/android`): a Coil fetcher for `ThumbRef(host, share, path,
  mtime#size, size)` over each host's pinned `transfer` client, drawn over the type glyph in list
  rows and grid cells (the glyph stays when the host cannot make one). Cache key and disk cache
  entry carry the file's mtime and size, so an edited file refreshes, and never the token. `503
  generating` (and `429`) is retried after `retry_after_ms`, clamped to 0.1-5 s, up to 3 times,
  then the glyph stays; permanent refusals (415, 413, 404...) are remembered per file version.
  Requests carry `priority=visible|prefetch`; a per-host scheduler (4 slots) serves visible rows
  first, rows that scroll away cancel their request on the wire, and the 12 rows after the
  viewport are prefetched. Size is density based, from the host's `thumb_sizes`, capped at 256 px
  on phones and 512 px on tablets. JVM unit tests cover retry, scheduling, the disk cache,
  remembered refusals and the HTTP request against a pinned MockWebServer; the Compose test
  (compile only until WP-29) checks thumbnails appear within 5 s, and the host fixture test is
  deferred to WP-29.
- Android hosts, shares and browser (WP-23, `client/android`): Hosts screen with a 20 s online ping
  (`GET /v1/host` then `/v1/me`), relay chip, last seen, "paired as", rename and forget, pull to
  refresh and the "Private network" hint; Shares screen refreshed by `shares.updated`; Browser with
  list/grid, sort (directories first, persisted per share in DataStore), kinds filter, breadcrumb,
  cursor paging, debounced search with a partial-results indicator, Recent tab and multi-select.
  Listings and shares are stored in Room (`hosts`, `shares`, `listing_snapshots`, schema exported)
  for instant back-navigation, `If-None-Match` revalidation and offline display with a "cached"
  chip; stale data is shown only when the computer is unreachable, never for a refusal. Defines the
  `HostRepository`/`TokenStore` contract WP-22 completes, `BrowseRepository`, `EntryTarget` and the
  `onOpenFile`/`onFetchSelected` navigation hooks for WP-25/WP-27. JVM unit tests cover paging,
  ETag/snapshots, offline rules, sort persistence and the ViewModels; Compose tests (compile only
  until WP-29) cover list rendering against a fake repository.
- Android network layer (WP-21, `client/android`, `fyi.arlo.gander.core.net`): `GanderTrustManager`
  accepts a host only if the leaf certificate's SPKI SHA-256 equals the pin from pairing (no system
  trust store, no CA, no date check), `PinnedHostnameVerifier`, TLS 1.3 only; `GanderHttpClients`
  builds the per-host `api` (connect 5 s, read 30 s, WebSocket ping 20 s) and `transfer` (60 s idle)
  clients with an 8-request dispatcher, no redirects, cookies, cache or logging; bearer,
  `X-Gander-Protocol` and `User-Agent` interceptor (`BearerToken` never prints itself);
  `HostEndpoint` address fallback that remembers the working address and refreshes from `/me`;
  `GanderError` with one subclass per protocol error code plus transport failures; typed
  `GanderApi`; `/v1/events` WebSocket client; kotlinx.serialization DTOs for every schema in
  `protocol/openapi.yaml` with forward-compatible enums; `ObservingTrustManager` for pairing flow
  B's first contact. Unit tests use MockWebServer with per-run generated certificates and decode and
  round-trip every example in `protocol/openapi.yaml` (read from the repo, so drift fails the
  build).
- Android client scaffold (WP-20, `client/android/`): Gradle 9.6.0 wrapper, AGP 9.5.0, Kotlin
  2.4.21, Compose (BOM 2026.06.01), NDK 28.2.13676358, package `fyi.arlo.gander`, minSdk 26, compile
  and target SDK 36; version catalogue with OkHttp 5, Media3, Coil 3, `org.jitsi:webrtc`, CameraX,
  ZXing core, DataStore, Room, Navigation; `dataExtractionRules` and `fullBackupContent` excluding
  all app data; lint baseline; unit and instrumented test source sets; placeholder Hosts screen,
  `AppGraph` and `core/net`, `core/data` package markers. `client-android.yml` installs the NDK.
  Libraries are the newest releases that compile against API 36 (compileSdk 37 lines wait for the
  target bump).

### Spikes and findings

- Stream spike findings and ADR flip (WP-45, gate G4):
  `docs/specs/2026-11-01-stream-spike-findings.md` gains a "Summary and decisions" section, one
  consolidated matrix with a row for each of the 22 spike items (8 pass, 6 partial, 1
  deferred-device, 2 deferred-human, 5 skipped, 0 fail) and the spike spec's thresholds scored
  against the measurements (encode under 6 ms on the iGPU fails as written, webrtc-rs adapts in 5.5
  s with a 2 s buffer, glass-to-glass and tap-to-effect are device-gated). Decisions: webrtc-rs
  0.21.x accepted with conditions (delay-based estimator, PLI interceptor, liveness messages,
  trickle ICE; `str0m` is blocked by RUSTSEC-2026-0387 until it ships on `dimpl` >= 0.9), an own WGC
  wrapper, a Media Foundation hardware encoder, and `SendInput` never while locked. ADR-0001's
  streaming-library line and ADR-0005's D12 line are Accepted with an Evidence section each;
  `docs/architecture.md` and `docs/context.md` (Night 1 results, next actions, owner questions) are
  updated. Security finding for the owner, not edited into `docs/security.md`: WGC captures and
  `PostMessage` injects while the session is locked, so the host must enforce "no Stream while
  locked" itself.
- Stream spike, Android and input (WP-44): `spikes/stream/android/` (throwaway Gradle project,
  package `fyi.arlo.gander.spike.stream`, versions from the client catalogue, `org.jitsi:webrtc`
  155.0.1) answers the host's WebRTC offer, renders the H.264 track full screen with a frame counter
  overlay and sends taps as normalised coordinates; `spikes/stream/input/` (`spike-input`) streams a
  `gander-testwin` window, maps taps through the window frame and injects them with `SendInput` and
  `PostMessage`, and `spike-input matrix` measures matrix items C19, C20 and the DPI mapping without
  a phone. `spike-webrtc` is now a library plus its binary. Findings:
  `docs/specs/2026-11-01-stream-spike-findings.md`, "Android + input (WP-44)".
- WebRTC spike (WP-43, `spikes/stream/webrtc`, crate `spike-webrtc`): the WP-42 hardware H.264
  stream of the test window sent as a webrtc-rs 0.21.1 video track (ring crypto, host candidates
  on 127.0.0.1 only, no STUN/TURN/mDNS, TWCC + GCC + pacer), received, depacketised and decoded
  (ffmpeg) by a loopback viewer in the same process; `input` data channel echoing JSON; plain
  WebSocket signalling on 127.0.0.1; an in-process UDP relay throttles the link on a schedule
  (substitute for clumsy/QoS policy). GCC drives the encoder bitrate: runtime `MeanBitRate` on
  NVIDIA (`Encoder::set_bitrate`, new), encoder re-creation on Intel (its MFT ignores the runtime
  change and refuses `MEEncodingParameters`); a PLI/FIR forwarding interceptor makes keyframe
  requests reach the host. The host was repeated with str0m 0.24.1 per ADR-0005 D12
  (`spikes/stream/webrtc/str0m/`, not compiled by default: str0m pulls RUSTSEC-2026-0387 through
  `dimpl` 0.7, so `cargo deny` fails with it): webrtc-rs adapted in 2.5 s behind a 200 ms buffer
  but 5.5 s behind a 2 s one (its GCC reacted to loss only), str0m in 1.0-1.5 s. Results under
  `spikes/stream/webrtc/results/`; findings appended to
  `docs/specs/2026-11-01-stream-spike-findings.md`.
- Encode spike (WP-42, `spikes/stream/encode`, crate `spike-encode`): Media Foundation hardware
  H.264/HEVC encoders per adapter (`MFTEnum2` + `MFT_ENUM_ADAPTER_LUID`), fed zero-copy from WGC
  textures through a D3D11 video-processor BGRA->NV12 step, low-latency CBR, GOP and forced IDR;
  measures per-frame latency, sustained ms/frame, bitrate and the cross-adapter copy (C12) on the
  Intel iGPU and NVIDIA dGPU at 1080x2280 and 1920x1080, and commits an Annex-B dump for WP-43
  (`spikes/stream/encode/results/wp43-h264-1080x2280.h264`). Findings appended to
  `docs/specs/2026-11-01-stream-spike-findings.md` (the NVIDIA MFT needs the Optimus export; the
  Intel MFT needs a 1 ms timer resolution).
- Files-app spike (WP-47, `spikes/files-app`, throwaway, own Gradle project): a `DocumentsProvider`
  that serves files from an in-process loopback (127.0.0.1) HTTP Range server through
  `StorageManager.openProxyFileDescriptor`, logging every `onRead` offset and size. A PowerShell
  driver boots the `gander` AVD headless, drives the system Files app (browse, open, copy) and a
  platform `MediaPlayer`, runs controlled sequential, random, parallel and slow-read probes, and
  writes logs and tables to `spikes/files-app/results/`. Findings (read pattern table, threading,
  timeouts, WP-60 implications): `docs/specs/2026-11-01-files-app-spike-findings.md`.
- Capture spike (WP-41): `spikes/stream/capture` (crate `spike-capture`) captures one HWND with
  Windows Graphics Capture into BGRA8 D3D11 textures on a caller-created device (any adapter,
  video support, multithread protected), zero-copy over a bounded channel with QPC timestamps; the
  `spike-capture --matrix auto` runner measures C1-C5, C9-C11, C15 against `gander-testwin`.
  `windows-capture` 2.0.1 (MIT) is kept as a comparison backend only: it owns its device on the
  default adapter without video support. Findings in
  `docs/specs/2026-11-01-stream-spike-findings.md` (no occluder leakage; minimised windows deliver
  no frames; menus need `IncludeSecondaryWindows`, modal dialogs are never included; WGC keeps
  capturing while the session is locked, so the host must enforce the unlocked-only rule).
- Identity spike (WP-46): `spikes/identity` (crate `spike-identity`) asks the local Tailscale
  LocalAPI pipe and CLI for `status` and `whois` from an unelevated process, classifies each peer's
  path, and has a `--redact` mode for anything written to disk; findings in
  `docs/specs/2026-11-01-identity-spike-findings.md` (the pipe needs identification-level QoS, the
  relay rule needs `Online` and `Active`).
- Test window (WP-40): `gander-testwin` (`host/gander-testwin/`) is a per-monitor-DPI-aware Win32
  window that paints a 60 Hz frame counter (decimal digits plus a 24-cell binary strip), a moving
  box that changes colour when clicked, the local clock and two exact colour patches (magenta
  `RGB(255,0,255)` top-left, green `RGB(0,255,0)` bottom-right); title from argv; Ctrl+P popup menu
  and tooltip, Ctrl+D modal dialog; `--self-test` exits 0 after 20 s; a per-process,
  current-user-only named pipe (`\\.\pipe\gander-testwin-<pid>`) opens a second window, minimises,
  restores, reports state and pixel layout (protocol in `host/gander-testwin/README.md`); audio
  `tone` command is a stub hook. The library half (`layout`, `render`, `protocol`) lets later spikes
  decode the counter and check the patches from captured pixels. Adds `windows` 0.62 to the
  workspace dependencies.

### Build, CI and tooling

- Release builds also strip local folders from C code: `cargo xtask installer-build` and
  `installer-check --binary` set `CFLAGS_x86_64_pc_windows_msvc` to an MSVC `/d1trimfile:` per
  remapped folder, so libopus's assertion messages no longer carry the cargo registry path (260
  strings in the 0.1.0 host before the fix, 0 after).

- `cargo xtask mockups [--browser <path>] [--only <id>] [--scale <n>] [--jobs <n>]
  [--allow-fallback-fonts]`: renders every screen of the clickable UI mockups to PNG in the light
  and dark themes (`docs/design/mockups/png/<group>/<id>-<theme>.png`, 96 images) and writes the
  index `docs/design/mockups/README.md` from the page's own screen registry. Headless Microsoft
  Edge (or another Chromium) with a throw-away profile under `target/mockups/`; the window of each
  shot is the measured device frame, so the image is the frame and nothing else. Output is
  deterministic (a second run writes nothing), re-encoded with the `png` crate with every
  ancillary chunk dropped, and stops when the web fonts did not load. A unit test fails when a
  screen has no image or index entry. `cargo xtask icons` also writes
  `brand/png/gander-lockup-reversed-1440.png` (the lockup for dark backgrounds).
- Reproducible, path-free release exes: `cargo xtask installer-build` and `installer-check
  --binary` remap the workspace, cargo home, rustup home and sysroot (`--remap-path-prefix`,
  computed from the environment, `xtask/src/repro.rs`) and fail if an exe still names a local
  folder; release links of `gander-host` and `gander-render` add `/Brepro`. User-profile path
  strings in the exes: 960 and 121 before, 0 after; two builds in different directories are
  byte-identical (`docs/release/reproducible-builds.md`).
- `cargo xtask e2e-stream`: the host stage no longer sends `front` before the tap; it checks the
  host brought the test window forward at connect and falls back to `front` as the client does.
  The Android stage runs `park-watch` without `--front` (the flag stays, optional).
- `cargo xtask e2e-stream [--no-build] [--android] [--skip-engine]` (WP-57): Stream mode end to end
  against the loopback test host with `gander-testwin` as the only application and the loopback
  viewer as the phone (`gander-e2e stream`). Host stage: pair, events socket, `POST /v1/stream`,
  `window_found`, offer/answer, `streaming`, frames decoded with ffmpeg, the parked box found in
  the decoded pixels in the colour the window reports, a tap on it (after `{"t":"front"}`) that
  changes the colour on the pipe and in the decoded pixels, keepalive while static, pause/resume
  on `control`, a simulated lock ends the session, `DELETE ?close_app=true` closes the window, the
  kill switch. Engine stage: the same capture, encode, WebRTC and decode path in process (lock
  guard faked), which also runs while the laptop is locked. A really locked session makes the
  host refuse Stream: the harness then checks `412 host_locked` and the kill switch and reports
  the session steps `deferred: session locked` (input is never posted instead). `--android` runs
  `StreamViewerFixtureTest` on the `gander` AVD with the box position the host stage measured
  (`gander-e2e park-watch` parks and fronts each test window the phone opens), waits while
  another emulator runs and always kills its own. Report: `target/e2e/stream/report.json`.
  First run (2026-11-02, session locked): 10 passed, 0 failed, 11 deferred.
- `cargo xtask e2e-android` leaves `StreamViewerFixtureTest` out of its run (it needs the stream
  harness); its deferral note now reads `deferred: run by cargo xtask e2e-stream --android
  (WP-57)`.

- Supply chain (WP-82): a CycloneDX 1.5 SBOM for each app, an embedded dependency list in the host
  executables, Dependabot, and reproducible-build notes (`docs/release/reproducible-builds.md`).
  `cargo xtask sbom` writes `target/sbom/gander-host.cdx.json` by hand from `cargo metadata` and the
  `Cargo.lock` checksums (no cargo-cyclonedx): 349 third-party crates plus 4 first-party, each with
  a `pkg:cargo` purl, SPDX licence and SHA-256; build-only crates (build scripts, proc macros) are
  `scope: excluded`. It is validated against the vendored CycloneDX 1.5 JSON schema
  (`xtask/schemas/cyclonedx-1.5/`, checked by a small validator in `xtask/src/jsonschema.rs`, no
  new crate) and is deterministic (`SOURCE_DATE_EPOCH` or the HEAD commit time);
  `cargo xtask sbom --check <file>` validates any SBOM. The Android SBOM is
  `./gradlew --no-daemon cyclonedxSbom` (CycloneDX Gradle plugin 3.5.1, pinned in the version
  catalogue, configured in the root `build.gradle.kts` only): the 228 components of
  `releaseRuntimeClasspath` in `target/sbom/gander-android.cdx.json`. Without `cargo auditable`
  (not installed), `gander-host.exe` and `gander-render.exe` carry their dependency list in a
  `.dep-v0` section in the `cargo auditable` format (zlib JSON): both `build.rs` files include
  `host/build-support/auditable.rs`, which writes a small COFF object and hands it to `link.exe`;
  the same code walks the graph for the SBOM. The MSI installs the SBOM as
  `sbom\gander-host.cdx.json` (new component `Cmp_Sbom`, bind path `sbom`), `installer-build`
  generates it first, builds with `--locked`, and fails unless both exes carry a list that matches
  it; `installer-check` validates the SBOM and `--binary` checks the exe. CI: an SBOM step and
  artefact in `host-windows.yml` and `client-android.yml`, plus a Gradle wrapper checksum check
  (jar and distribution against gradle.org). `.github/dependabot.yml`: weekly grouped updates for
  cargo, the three Gradle projects and GitHub Actions. No `rust-toolchain.toml` (it would force a
  toolchain download); the doc says how to add it.
- WiX 5 MSI (WP-1A follow-up): `installer/main.wxs` is ported from WiX v3 to WiX 5 (the v4 schema:
  `Package Scope="perUser"`, `StandardDirectory`, `FileRef` custom actions with `Condition`
  attributes, fixed component GUIDs, `WixUI_Minimal` from `WixToolset.UI.wixext`, the lens icon as
  `ARPPRODUCTICON`, and a Start menu entry that runs `gander-host.exe --open`). The design is
  unchanged: per-user, autostart through `gander-host --autostart on`, the separate elevated
  firewall step, uninstall removes the task and the rules. `cargo xtask installer-build` replaces
  the cargo-wix path (`icons --check`, notices, release build of `gander-host` and `gander-render`,
  `wix build` with named bind paths into `target/installer/Gander-<version>-x64.msi`,
  `wix msi validate`, and an administrative extract that installs nothing) and
  `cargo xtask installer-check` is rewritten for the v4 schema and, with the `wix` tool present,
  does a dry `wix build`, `msi validate` and extract against stand-in binaries. Built here:
  `Gander-0.0.0-x64.msi`, 7.7 MiB, unsigned, `wix msi validate` clean, seven files in the
  administrative extract. Toolchain: the .NET SDK 8.0.427 (winget, machine-wide), `wix` 5.0.2 and
  `WixToolset.UI.wixext` 5.0.2; paths in `installer/README.md`. The
  `[package.metadata.wix]` table and `GANDER_REPO_ROOT` are gone. The MSI has not been installed.
- `cargo xtask icons [--check]` (Lens logo): rasterises `brand/*.svg` with `resvg` (Apache-2.0 OR
  MIT, tiny-skia BSD-3-Clause; passes `cargo deny`) into committed files, so no build needs a
  rasteriser: `gander.ico` (16, 20, 24, 32, 40, 48, 64, 256 px), the 64 px window icon, the tray
  PNGs (4 states x 16/20/24/32 px), brand PNGs and two legibility review sheets. Deterministic;
  `--check` and a unit test fail when a committed file is stale.
- `cargo xtask build-host [--release]` and `cargo xtask run-host [--release] [-- <args>]` build
  `gander-host` and `gander-render` in one cargo call, so the render worker is always next to the
  host. `cargo xtask e2e-android` runs `PairingInstrumentedTest#qrPairingThroughTheAddHostLogicFinishes`
  (flow A through the Add host logic) with a code from the test host's `qr` command, redacted from
  the logs.

- `cargo xtask e2e-android`: the skips of `StreamViewerFixtureTest` (it needs a host with a real
  stream and the frozen box position) are a named deferral, `deferred: needs cargo xtask e2e-stream
  (WP-57)`, in `summary.txt` and `summary.json`, and no longer fail the gate. The list holds exact
  class names (`DEFERRED` in `xtask/src/e2e_android.rs`); any other skip, and any failure in that
  class, still fails.
- `cargo xtask docs-check` (WP-1C, `xtask/src/docs.rs`): walks every Markdown file (not `target/`,
  `.worktrees/`, `node_modules/`, `build/`) and checks that each relative link, image, reference
  definition and `href`/`src` target exists with exactly the spelling on disk (GitHub is
  case-sensitive) and stays inside the repository, and that each `#anchor` into a Markdown file
  matches a heading (GitHub slug rules, repeats get `-1`, `-2`) or an `id`/`name` attribute. Code
  blocks, code spans and HTML comments are ignored; external links are counted and never fetched.
  Exit 1 lists each broken link with file and line. The link parser, the slugger and the resolver
  are unit-tested, one test runs the check over the repository's own docs, `test-all` runs it, and
  `.github/workflows/docs.yml` runs it on Markdown changes.
- Emulator end-to-end (WP-29, gate G3): `cargo xtask e2e-android` starts the test-hooks host on
  127.0.0.1 over a generated fixture share, pairs two test devices from the machine
  (`gander-e2e pair`, token handed over in a temp file, never printed), boots the `gander` AVD
  headless, installs the debug and androidTest APKs and runs the whole instrumented suite against
  the real host through `10.0.2.2` (pair, list, thumbnails, PDF page, text slices, video playback,
  50 MiB fetch with forced reconnect and resume), then revokes one device through the host's stdin
  and checks the client reports `TokenRevoked` (401). New `HostSessionFixtureTest` (list and
  revoke). JUnit XML per class and a summary in `target/e2e/android/`; tokens are redacted from
  every file written; the emulator is always killed. Without an AVD the JVM unit suite runs and
  G3 is reported `deferred: needs emulator`.
- Host integration harness (WP-1B): `cargo xtask e2e-host` builds the test-hooks host, generates a
  fixture share (images, a 3-page PDF, UTF-16 text, nested, unicode and hidden names, a 24 MiB
  file, a deny-ACL folder), starts the host on 127.0.0.1 port 0, pairs through the test hook and
  runs the conformance suite (`host/gander-e2e`, pinned TLS client): every endpoint of
  `protocol/openapi.yaml` with a schema-validated success case, every error code reachable from
  outside (the rest listed as `not_reachable` with a reason), and `/v1/events` (hello, host.state,
  share.changed, ping, device.revoked). Report in `target/e2e/report.json`; the host is always
  killed (also through a kill-on-close job object). The schema validator moved to
  `gander_core::protocol::schema`. Host wiring done with it: events are part of the API state
  (`/list` arms the directory watch before listing, a config change replaces the events' share view
  and sends `shares.updated`, `capabilities.events` is true), `/me.network.relayed` comes from the
  trust network, `--test-approve` also accepts `Host: 10.0.2.2` on loopback (Android emulator),
  `--test-grant <share>=<perms>` grants approved test devices, and the test host reads
  `revoke <device-id>` on stdin. Bugs it found and fixed: thumbnails and previews always failed with
  500 because the render worker's handle duplicate asked for more access than the resolver's handle
  has; axum's plain-text rejections (oversized body, method not allowed) are now protocol error
  bodies (`too_large`, `bad_request`).
- `cargo xtask check-elf-alignment <dir>` now also checks APKs and AABs found inside the directory
  (it used to look only for loose `.so` files and passed vacuously on a build output folder).
- Repository scaffold (WP-01): Cargo workspace with empty crates `gander-core`, `gander-win`,
  `gander-stream`, `gander-render`, `gander-host`, `gander-testwin`; shared
  `[workspace.dependencies]` and `[workspace.lints]`; `rustfmt.toml`, `clippy.toml`,
  `.editorconfig`, `deny.toml` (permissive licences only, advisories, crates.io only).
- `cargo xtask` (`xtask/`): `preflight` (master plan 1b checks, optional markdown report),
  `test-all`, `vectors-check`, `check-elf-alignment` (Android 16 KB page-size check for APKs,
  directories and `.so` files, runs on Windows and Linux). Aliases `cargo xtask` and `cargo lint`.
- CI workflows: `host-windows.yml` (fmt, clippy, build, test, vectors, cargo-deny on
  windows-latest) and `client-android.yml` (Gradle unit tests, lint, ELF 16 KB check on Ubuntu;
  Gradle steps activate when `client/android/` exists). Actions pinned to commit SHAs.
- `LICENSE` (Apache-2.0, the working default of ADR-0003) with SPDX headers on Rust sources, and a
  draft `SECURITY.md` (disclosure address placeholder, supported versions, no bug bounty).
- Preflight report for the first autonomous run (`docs/reports/2026-11-01-preflight.md`);
  Android emulator 37.2.13, `system-images;android-36;google_apis;x86_64` and the `gander` AVD
  installed; PowerShell 7.6.9 installed; `cargo-deny` 0.20.2 installed.

### Docs and decisions

- UI mockup images: `docs/design/mockups/png/` holds a PNG of every one of the 48 mockup screens in
  the light and dark themes (about 6 MiB in all, device frame only, transparent corners, no
  metadata), indexed with each screen's purpose in `docs/design/mockups/README.md`. The page gained
  a `?capture` mode (frame only, scale 1) for the renders; normal viewing is unchanged. The sample
  profile path in the Shares mockup is now `C:/Users/alice/Documents` (was `robin`), matching the
  sample account alice@example.com. Regenerate with `cargo xtask mockups`.
- Real-application Stream checklist for the owner (WP-57):
  `docs/specs/2026-11-02-stream-real-app-checklist.md` (PowerPoint, Edge PDF in the isolated
  profile, Photos, Notepad, Blender if installed; steps from the tablet, what to observe and a
  results table to fill in).

- UI redesign proposal (design only, no code changed): `docs/design/2026-11-02-ui-redesign.md`
  defines the design system (goose-down neutrals, slate ink, greylag-beak orange as the single
  accent used only for live, default and selection; light and dark tokens with contrast ratios;
  Android and Windows type scales; the "work rail" glyph that shows which device does the work),
  the screen inventory with required states, and the mapping onto Compose `MaterialTheme` and
  egui `Visuals` (Mica approximated without blur). `docs/design/mockups/index.html` is a
  self-contained clickable mockup of 48 screens: Android phone, the tablet two-pane browser and
  stream, and the Windows tray, windows, toasts and kill switch. Open questions for the owner
  are listed at the end of the document.
- Docs sync (WP-1C): `CLAUDE.md` Status says what is built (Phase 0 spikes; the Phase 1 host and
  Android client with gates G0-G4 passing; Phase 2 WP-50 to WP-54; WP-55 to WP-57 not started) and
  its Commands table lists every xtask plus `gander-host --ui-smoke` and `--autostart` (the Commands
  section first listed the real commands at WP-01); `README.md` gains "A note on relays" and a
  status that matches the repository; `docs/context.md` records the Phase 2 results, the deferred
  runs and the Night 2 next actions; ADR-0002 and ADR-0007 gain Evidence sections (LocalAPI pipe
  DACL and QoS; the job-object CPU limit, Office COM outside the job object, the egui root
  viewport); this changelog is grouped by area.
- Plan review 2026-11-01: gaps, risks and research synthesis
  (`docs/research/2026-11-01-plan-review.md`).
- Implementation specs: protocol v1, pairing and trust, path resolution, preview renderers,
  stream launch policy, stream spike, Android client v1 (`docs/specs/2026-11-01-*.md`).
- Shared hostile path corpus for every host implementation (`protocol/test-vectors/paths.json`).
- New ADRs: 0005 transport and protocol, 0006 stream launch policy, 0007 process model. ADR-0001
  (stack) and ADR-0002 (network trust) accepted by default; ADR-0003 licence default Apache-2.0.
- Executable master plan for autonomous implementation runs
  (`docs/plans/2026-11-01-master-plan.md`).
- Architecture, security, roadmap and context updated to match the decisions.
- Name the project Gander (ADR 0004), replacing the "OTG View" codename.
- Project planning docs: vision, landscape research, architecture draft, threat model, roadmap,
  ADRs.
