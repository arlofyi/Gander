# Visual direction research (2026-12-19)

Three directions were proposed after a survey of top-rated and award-winning apps; **A, Slate & Signal,
was chosen** (see `../2026-12-19-slate-and-signal.md`).

## What the leaders share

- Neutral-first palettes with colour only for meaning; neutrals tinted from a base hue (Linear's
  LCH rebuild, Things, Raycast).
- Hairline borders plus soft layered shadows instead of heavy cards; concentric radii
  (inner = outer - padding, as Apple's 2025 design language does).
- M3 Expressive on Android (Files by Google 2025): bigger shapes, springs, wavy progress.
- Tailscale 1.106 on Windows moved from a tray menu to a real window with a sidebar, a device list
  and a detail pane, keeping the tray for quick actions: the closest peer to Gander's host.
- Desktop needs density (1Password 8 "Knox" was criticised for wasted space); tablets matter
  (Play Best of 2025 large-screen pick).

Sources: linear.app/now/how-we-redesigned-the-linear-ui, design.google (M3 Expressive research),
9to5google.com (Files M3 Expressive, 2025-08), tailscale.com/blog/windows-gui-features-1106,
developer.apple.com/design/awards/2025, bitwarden.com/blog/2026-design-update.

## The three directions

- **A. Slate & Signal** -- tinted slate neutrals from the Lens ink, ink commands, a teal accent for
  focus and links, orange only when someone is looking. Echoes Linear, Raycast, Tailscale, 1Password.
- **B. Pebble** -- soft M3 Expressive, spruce-teal primary, large radii, shape morphing. Rejected:
  reads as generic Material on Windows, low density on desktop, second brand colour dilutes orange.
- **C. Instrument** -- true greys, hard rules, mono uppercase labels, "REC" orange. Rejected:
  derivative of Nothing / Teenage Engineering, feels like surveillance, hurts readability.

Why A: the palette carries the security promise (orange appears only when someone is looking), it
grows from the Lens mark, it uses the visual language technical users read as quality, and it is
cheap to build well in egui and maps cleanly onto M3 colour roles. Pebble's larger radii and
spring motion are borrowed for Android.
