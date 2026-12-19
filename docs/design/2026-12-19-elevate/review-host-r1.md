# Host UI review, round 1 (2026-12-19)

Independent review of the merged host redesign (renders of every window, light and dark, plus the
diff from 2584331). Verdict: **FIX NEEDED**; nothing security-blocking (kill switch and
being-viewed indicator intact; no idle repaint; no test weakened; font licences shipped).

## Visual (ranked)

1. Two filled primaries on every page: sidebar "Add a device" plus the page action. Sidebar becomes secondary/ghost.
2. Activity is a raw dump (key/value Detail, internal event names, fake seconds). Reuse Home's sentences, one short human detail phrase, HH:MM.
3. Contradictory status: sidebar "Listening on Tailscale" (green) while Home says "Needs attention". Sidebar follows the worst state.
4. Network buries the problem; Adapter/Interface rows duplicate. Failing check first with its fix; "See details" lands on it.
5. Paused state repeats the countdown three times with two banners. One "Paused" hero with "Resume now"; hide the network warning while paused.
6. Settings: one card per setting, missing icon column alignment, Port description wraps under the field. One card per section, hairline rows, consistent icon column.
7. Jargon and raw identifiers ("relayed (DERP)", login names, model codes, "POWERPNT.EXE", ISO dates, "port 42637"). Plain names, locale dates, technical details in a details row.
8. Home density: update opt-in clipped at 1040x700, two "Turn on" buttons on first run, truncated tile subtitle, "1 min ago" outweighs counts.
9. Devices: offline listed above live; Revoke on every card at equal weight. Live first; Revoke into a More menu.
10. Pairing/dialog copy: "click Deny" twice, "approve" vs "Allow", success without the device name, green "ready" at 1 of 4 steps, equal-width Cancel, stray leading dots.
- Also: no 1 px window edge without decorations; flyout Lens tile vanishes in dark; flyout sun icon unlabelled.

## Code

1. Undecorated windows on Windows lose DWM shadow, Win11 rounding and Snap Layouts (`app.rs`). Set the corner preference and a 1 px border; verify on Windows 11.
2. Overlays assume transparency (`clear_color` zero, `screen::MARGIN` 0): without a compositor they get black corners and sit flush at the edge; the pill's clear gutter eats clicks. Keep a margin and size the pill window to the pill.
3. Breathing repaints every viewport at ~30 fps during a stream. Lower the rate (12-15 fps).
4. QR module scale chosen in points, not pixels: uneven modules at 125/150%.
5. Reduced-motion read once, synchronously; KDE not read.
6. Fonts README says licences ship under `licenses/`; they ship at the archive top level.
7. `pages/add_device.rs`: a run of 14 spaces inside a string literal.
