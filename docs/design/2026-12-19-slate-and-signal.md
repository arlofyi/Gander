# Slate & Signal: Gander's new visual direction

- Status: Accepted by the owner's "just build it" (2026-12-19); supersedes the visual layer of
  [2026-11-02-ui-redesign.md](2026-11-02-ui-redesign.md). Flows, strings' meaning, security rules
  and the specs it links still hold.
- Scope: the host's tray and settings app (Windows and Linux, egui) and the Android client
  (phone, tablet).
- Inputs: [host audit](2026-12-19-elevate/audit-host.md), [Android audit](2026-12-19-elevate/audit-android.md),
  [rulebook](2026-12-19-elevate/rulebook.md) (every builder and reviewer uses it),
  [direction research](2026-12-19-elevate/direction-research.md).

## 1. Intent

The owner wants Gander to feel premium and polished, on par with the most popular, top-rated apps,
and chose a **new visual direction** over polishing the old one. The 2026-11 design was clean but
plain: system fonts (thin Ubuntu-Light on Linux), no motion, flat grey-on-grey, stock widgets, no
first run. Slate & Signal is a calm, dark-first instrument whose palette carries the product's
promise: **orange appears only when someone is looking.**

### Goals

- A single design language across host and Android, from one token table (section 3).
- Typography that carries hierarchy: Inter and JetBrains Mono bundled in both apps.
- Purposeful motion everywhere it explains something; nothing when reduced motion is on.
- Every main screen designed in its empty, loading, error and offline states.
- First-run guidance on the host (setup checklist) and a pairing ceremony on both sides.
- Signature moments: the "being viewed" state, the Preview / Fetch / Stream choice, the thumbnail
  that grows into its preview.

### Non-goals

- No behaviour, protocol, permission or security change. No new server endpoints.
- No compileSdk bump (stays 36), no Compose/Navigation upgrades that need it.
- No real Mica/acrylic on Windows in this round (cannot be verified on Linux; listed as follow-up).
- No dynamic colour on Android (orange must keep its meaning).

### Anti-goals (a failure even if it "works")

- Orange used as decoration, for selection, or for the default action.
- Polish that hides a security state (the live indicator and kill switch must be at least as
  visible as before).
- Continuous repainting on the host when idle (it runs on the integrated GPU by default).
- Broken or weakened tests: test tags stay; copy changes update their tests in the same commit.

## 2. Principles (replace section 2 of the 2026-11 doc)

1. **Signal, not decoration.** Neutral slate everywhere; teal for focus and links; orange only
   for "someone is looking" (live sessions, the being-viewed pill, the live tray beak, Stream when
   chosen). Selection and defaults use ink and tone, not orange.
2. **Say where the work happens.** Every Preview / Fetch / Stream choice names the device that pays.
3. **Depth by tone and hairline.** Three elevation levels; layered, tinted shadows in light; lighter
   tone plus a top highlight in dark.
4. **Type does the hierarchy.** One sans, one mono, a 1.2-1.25 scale, tabular numbers.
5. **Motion explains.** Origin, destination or change of state; short; springs on Android; frequent
   actions near-instant.
6. **Honest states.** Unavailable things stay visible with the reason in place.
7. **Dense on desktop, generous on touch.** 32 px desktop rows; 56-72 dp phone rows; 48 dp targets.

## 3. Tokens

Same names on both platforms. Contrast ratios are WCAG 2.x against `bg` unless noted.

### 3.1 Colour

| Token | Light | Dark | Use / contrast |
|---|---|---|---|
| `bg` | `#f4f6f7` | `#0e1417` | Window / screen background |
| `surface-1` | `#ffffff` | `#151d21` | Cards, sheets, dialogs, flyout |
| `surface-2` | `#eef1f3` | `#1b2529` | Sidebar, nav bar, inputs, hover |
| `surface-3` | `#e3e8eb` | `#233035` | Pressed, selected row, chips, tonal buttons |
| `line` | `#d5dce0` | `#2a373d` | Hairlines (decorative) |
| `outline` | `#7d8b93` | `#607178` | Control edges, 3:1 for UI on `bg`, `surface-1` and `surface-2` (3.2 / 3.7, 3.5 / 3.4, 3.1 / 3.1) |
| `text-1` | `#142026` | `#e8eef0` | Titles, body (15.3 / 15.8) |
| `text-2` | `#4a5a63` | `#a9b6bc` | Secondary (6.6 / 8.9) |
| `text-3` | `#61707a` | `#7d8b92` | Metadata, captions, the floor for text (4.7 / 5.3) |
| `primary` | `#1d2a30` | `#e8eef0` | Filled buttons, switches on, selection marks |
| `on-primary` | `#ffffff` | `#0e1417` | (14.7 / 15.8) |
| `accent` | `#23708a` | `#6cb7cf` | Focus ring, links, progress, info (5.2 / 8.2) |
| `accent-container` | `#dcecf1` | `#16323b` | Info banners, selected-nav tint |
| `live` | `#e2682a` | `#f07a3a` | Live fill: tray beak, pill, live dot, Stream chosen |
| `on-live` | `#1d2a30` | `#0e1417` | Text on a live fill (4.4 at semibold 13+ / 6.7). Never white |
| `live-text` | `#c2501a` | `#f07a3a` | Orange as text: 16 px semibold+, or on `surface-1` (4.7) |
| `live-container` | `#fbe3d6` | `#3a2114` | Live banner background |
| `success` | `#1f7a4d` | `#4cc38a` | (4.9 / 8.4) |
| `warning` | `#8a5a00` | `#e0a43a` | (5.5 / 8.4) |
| `danger` | `#c4312b` | `#f2736b` | (5.1 / 6.6) |
| `scrim` | `#0e1417` at 40% | `#000000` at 60% | Behind sheets and dialogs |

Status is never colour alone: a dot always has a label or icon next to it.

### 3.2 Type (Inter; JetBrains Mono for paths, sizes in code-like contexts, pairing codes)

| Role | Desktop size/line/weight/tracking | Android |
|---|---|---|
| Display | 28/34/600/-0.02em | 32/40/600/-0.02em |
| Title | 17/24/600/-0.01em | 22/28/600/-0.01em |
| Heading | 14/20/600/0 | 16/24/600/0 |
| Body | 13/20/400/0 | 15/22/400/0 |
| Body strong | 13/20/500/0 | 15/22/500/0 |
| Label | 12/16/500/+0.01em | 13/18/500/+0.01em |
| Caption | 11/14/500/+0.02em | 12/16/500/+0.02em |
| Mono | 12/16/400 | 13/18/400 |

Tabular figures (`tnum`) for sizes, counts, times, progress and codes. No inline sizes outside the
scale. Bundle static weights Regular, Medium, SemiBold (Inter) and Regular, Medium (JetBrains Mono),
both SIL OFL 1.1; their licence texts ship with each app.

### 3.3 Shape

- Desktop: window 12, card/flyout 10, control 8, chip 6, small 4, pills full. Concentric nesting:
  inner radius = outer - padding (minimum 4).
- Android: card 16, sheet and dialog 28, list tile/thumbnail 12, chip 8, buttons full (pill),
  FAB 16.

### 3.4 Elevation

| Level | Light (layered, tinted `#142026`) | Dark |
|---|---|---|
| e1 resting card | 0 1 2 0 @6% | `surface-1` tone, no shadow |
| e2 raised (menus, dropdowns, toasts) | 0 1 2 0 @6% + 0 4 12 -2 @8%, 1 px `line` | `surface-2` + 1 px `line` + 0 4 12 -2 black @45% |
| e3 overlay (flyout, dialogs, sheets) | 0 2 4 0 @6% + 0 12 32 -8 @14% | `surface-2` + 1 px top highlight white @6% + 0 12 32 -8 black @55% |

### 3.5 Spacing

4, 8, 12, 16, 24, 32, 48, 64. Group gap at least 2x inner gap. Desktop page padding 32,
section gap 32, row 32 px (list) / 48-56 px (setting rows). Android screen margin 16 (phone),
24 (tablet); row 56-72 dp.

### 3.6 Motion

| Token | Desktop (egui, ease-out cubic) | Android |
|---|---|---|
| micro (hover, press, toggle knob) | 100 ms | `MotionScheme` fast effects / spring |
| component (dropdown, toast, flyout, nav indicator) | 160 ms | default spatial spring |
| screen (page change, sheet, dialog) | 220 ms | slow spatial spring / shared axis 300 ms |
| live breathing (only repeating motion) | 2.4 s, beak and live dot halo only | same |

Reduced motion (OS setting, or the host's `[ui] reduce_motion`): no movement, 100 ms cross-fade
or instant. Keyboard-triggered and very frequent actions (opening a folder on desktop, switching
nav with keys) are near-instant. The host never repaints while idle: animations request repaints
only while running.

### 3.7 Iconography

Keep Gander's hand-drawn 24-unit line icons on the host (stroke 1.5 at 16-20 px), adding missing
ones (home, chevron, check, external, copy, more, sun/moon, search, close, minimise, maximise).
Android keeps Material Symbols Rounded (already used) at weight 400, 24 dp; filled variant for the
selected nav item.

## 4. Host (egui) design

### 4.1 Window chrome

Custom title bar (decorations off) on the main and Add-device windows: 40 px high, `bg` colour,
left: Lens mark 16 px + "Gander" (Heading) + host name in `text-3`; right: minimise, maximise,
close (46x40 hit areas, close hovers `danger`). Drag on empty title-bar area, double-click
maximises, edge resize kept (egui `ViewportCommand::BeginResize`). Window corners 12 where the
platform allows; Windows 11 keeps its own rounding.

### 4.2 Layout

- **Sidebar** 232 px on `surface-2`: host status block on top (status dot + "Listening on
  Tailscale" + address in mono caption), nav items 32 px (icon + label + count in tabular
  `text-3`), selected item = `surface-3` fill + 2 px `primary` left bar sliding between items
  (component motion), hover = `surface-3` at 60%. Bottom: "Add a device" (primary) and
  "Disconnect everyone" (danger outline, always visible).
- **New Home page (first nav item)**:
  - Live hero when a session is active: `live-container` card with live dot, "Pixel 9 is viewing
    Q3 review deck.pptx", mode, elapsed time (tabular), and Stop (primary on live: ink text on
    `live` fill).
  - Otherwise a status hero: "Gander is ready" / "Not reachable yet" with the reason and fix.
  - **Setup checklist** while incomplete (private network found, a folder shared, a device
    paired, start at sign-in): each step a row with a check state and one action; dismissable
    once complete.
  - Overview tiles: Shares count, Devices (online / total), last activity; each clicks through.
  - Recent activity (5 rows) and the update notice as a slim inline row (moved from the top of
    every page).
- **Pages** (Shares, Devices, Activity, Network, Settings) keep their content and test labels but
  adopt: Display page title + one-line description in `text-2`; one primary action top right;
  section headings (Heading, 32 gap above, 12 below); cards on `surface-1` e1 with 10 radius;
  setting rows 52 px with title Body strong + description `text-2`.
- Shares: list pane rows with name + path in mono caption with **middle ellipsis**; permission
  matrix as a clean table with 32 px rows and check cells centred.
- Devices: rows with device glyph tile, name, status dot + label, network in mono caption,
  last seen; revoke as a text-danger button revealed in place, confirm names the device.
- Empty states: Lens mark at 48 px in `text-3`, one sentence, one primary action.

### 4.3 Components

Buttons (primary, secondary = `surface-1` + hairline, tonal = `surface-3`, ghost, danger),
32 px high (28 compact), radius 8, Label weight 500, press darkens one step in 100 ms. Toggle
(36x20, knob slides 100 ms). Checkbox (16, radius 4). Custom dropdown (button + chevron;
popup e2 with check on the selected row) replacing `ComboBox`. Text input (32 px, `surface-2`,
focus ring). Segmented control. Infobar (info = `accent-container`, warning, danger, live).
Tooltip (e2, Caption). Focus ring on every interactive widget: 2 px `accent`, 2 px offset.
Pointer cursor on everything clickable.

### 4.4 Tray, flyout, toasts, pill

- Tray icons unchanged in meaning (beak orange only when viewed).
- Flyout 320 px, radius 10, e3: header Lens + host name + status; one row per connected device
  with mode and a per-device Disconnect; full-width "Disconnect everyone" (danger) when anyone is
  connected; footer "Open Gander". Opens with 160 ms fade + 8 px rise.
- Toasts: e2 cards, variable height measured from content (fixes the clipped last toast), slide
  in from the edge 160 ms, stack with 8 gap.
- Viewing pill: properly rounded (transparent outside the pill), `surface-1` dark ink style with
  a breathing `live` dot, "Pixel 9 is viewing · 04:12" and Stop; fully opaque content.

### 4.5 Pairing (Add a device)

Two-column ceremony: QR on white (pure black/white modules; required by tests) in a 10-radius
card, and the manual code in large mono tabular groups. On request: device name, what it asks
to reach, and Approve (primary) / Deny; success state with a check and the device's name.

## 5. Android (Compose) design

### 5.1 Theme

Static M3 colour scheme from section 3.1 (`primary` = ink, `secondary` = accent teal,
`tertiary` = live orange used only by live components, containers from the token table), Inter
via `res/font`, a full M3 `Typography` from 3.2 (and remove all inline `.sp`), shapes from 3.3,
`MotionScheme` expressive-style springs from Material 3 where available in the current BOM
(fall back to `spring()` specs with the same character). Splash via `core-splashscreen` with the
Lens on `bg`.

### 5.2 Motion

- Navigation: shared axis X (forward/back) for depth, fade-through for top-level tabs; predictive
  back where Navigation 2.9 supports it.
- Folder navigation: `AnimatedContent` keyed on path, direction-aware slide + fade.
- Lists: `Modifier.animateItem()`; selection tint animates.
- Thumbnail to preview: shared element from the row/grid thumbnail to the preview, first frame
  from the cached thumbnail (Coil `placeholderMemoryCacheKey`).
- Bottom bar slides in and out; top bars collapse on scroll.
- Skeleton shimmer (static under reduced motion), shown only after 300 ms; one loading signal.
- Haptics helper: long-press select, mode choice, refresh, pairing success, stream end.

### 5.3 Screens

- **Hosts (home)**: large collapsing title "Your computers"; host cards (radius 16) with OS
  glyph, name, presence (dot + label + network path direct/relayed), last seen; a live card
  when streaming; empty state with Lens and "Add a computer".
- **Browser**: collapsing top bar with breadcrumb; rows 64 dp with 40 dp thumbnail tile
  (radius 12, image clipped to the same radius), name Body, metadata Caption tabular; grid view
  with large thumbnails; sort/filter chips; offline banner persistent.
- **File sheet**: header with the real thumbnail when available; the Preview / Fetch / Stream
  choice as three stacked option rows with the device that does the work ("Your PC renders it",
  "Downloads 38.2 MB to this phone", "Opens PowerPoint on your PC"), the recommended one marked
  with a "Suggested" tag in ink, one full-width primary button at the bottom ("Preview").
  Choosing Stream tints the button `live`. Keep `file-sheet-action-<wire>` tags on the options.
- **Preview viewers**: open from the thumbnail; minimal chrome that fades.
- **Fetch**: determinate progress with tabular figures and time left; success moment on done.
- **Stream viewer**: edge-to-edge; floating translucent toolbar (`surface-1` at 88%, radius full)
  that auto-hides after 3 s and returns on tap; 48 dp keys; live dot + elapsed time; End in
  `danger`.
- **Pairing**: steps with progress, the short code large in mono tabular groups, success moment.
- **Settings, Storage, About**: grouped lists, 56 dp rows, section headers in Label `text-3`.
- **Lock**: Lens, app name, biometric prompt; calm.
- **Tablet**: list-detail from Medium width up (not only Expanded); detail pane transitions.

## 6. Verification (both platforms)

- Host: `cargo fmt --check`, `cargo lint`, `cargo test -p gander-host`, `--ui-smoke --ui-no-native`
  renders every window light and dark; screenshots reviewed against the rulebook checklist;
  `cargo deny check` and `cargo xtask notices` pass with the bundled fonts.
- Android: `./gradlew --no-daemon assembleDebug testDebugUnitTest lintDebug assembleDebugAndroidTest`;
  new Roborazzi screenshot tests of the main `*Content` composables, light and dark, phone and
  tablet widths, reviewed against the checklist.
- Not verifiable here (owner): Windows rendering of the custom chrome, the Android app on a real
  device and `e2e-android` (needs an AVD).

## 7. Approaches considered

1. Polish only (same layouts, better craft): rejected by the owner.
2. Polish plus new experiences on the old look: rejected by the owner in favour of a new direction.
3. **New visual direction (chosen)**: three directions explored (Slate & Signal, Pebble,
   Instrument); Slate & Signal chosen for meaning, brand continuity with the Lens and buildability.
