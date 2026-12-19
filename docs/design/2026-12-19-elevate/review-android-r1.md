# Android UI review, round 1 (2026-12-19)

Independent review of the Android redesign (committed Roborazzi screenshots plus the diff from
2584331). Verdict: **FIX NEEDED**; nothing security-blocking (orange only for live state, test tags
and assertions intact, lint not baselined, Robolectric/Roborazzi test-only, splashscreen the only
new runtime dependency, no local paths).

## Visual (ranked)

1. File-sheet option styling inverted: unselected options are tinted, the unavailable one looks
   closest to selected. Available unselected = surface-1 + hairline; selected = surface-3 tint + 2 dp
   ink border; unavailable = bg fill, text-3, dashed or no border.
2. Option order changes per file. Fixed order Preview, Fetch, Stream; the suggestion is the tag
   and the preselection only.
3. Wrong type glyphs: every Office file maps to Slides (reads as "play"; close to the Stream icon).
   Split OFFICE into SLIDES / SHEET / DOC (`EntryPresentation.kt`, `EntryViews.kt`).
4. Browser header about 28% of the phone screen (title repeated in the breadcrumb, tabs, chips).
   Drop the crumb equal to the title; tighten to 18% or less.
5. Settings duplicated: gear on Computers while the bottom bar/rail has Settings; the "list" icon
   is ambiguous.
6. Tablets still say "this phone" (about 39 strings). Device-neutral or tablet variants.
7. Host details not redesigned: grouped cards, mono addresses and grouped fingerprint, Forget as a
   danger outline/text button.
8. Tablet forms stretch across the screen: cap at 560-640 dp, centred.
9. Banner left stripe curves inside a 16 dp card; Retry indented; "Cached 2 hr." chip clipped.
10. Copy and fixtures: duplicated "Waiting for approval"; device "robolectric" in the pairing shot;
    detail pane "2 MB" vs list "2.3 MB" and no thumbnail (use the same sample with a thumbnail);
    "Relayed" repeated; "Check downloads" unclear; "Work on" -> "Runs on"; pick-window rows lack
    affordance; "30 seconds" without a countdown.

## Code

1. `Segmented` 36 dp high: below the 48 dp touch target; keep the visual, make the touch box 48 dp.
2. Licences screen titled "Open-source licences" lists only the fonts: retitle "Font licences"
   (a generated list of every bundled library is a follow-up).
3. Reduced motion and TalkBack state read once; observe changes.
4. Hidden preview bars swallow taps; a tap there should wake the bars.
5. Browser title now appears twice (bar and last crumb): test risk for bare text lookups; fixed by 4.
6. Phone stream toolbar identity differs per state: keep the live dot whenever a session exists;
   file name in the End button's content description.
7. Confirm the live halo breathes (spec 3.6) with a static reduced-motion path.
