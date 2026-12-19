# Host UI review, round 2 (2026-12-19)

Verdict: **FIX NEEDED**. Round-1 findings V1, V4, V6, V8-V10, C2-C7 resolved; V2, V3, V5, V7 partial;
C1 (Windows DWM corners/shadow) compile-only, verify on Windows 11. No test weakened.

## Findings (ranked)

1. HIGH: the flyout header shows the firewall blocker instead of "Being viewed by ..." during a
   stream (`overlays.rs`, `match (blocker(data), dot)`). Live state wins; add a test.
2. MED: home-offline states the problem three times and shows a firewall banner that contradicts
   "no private network". Hide the firewall banner for `NoNetwork`; drop the duplicate subtitle.
3. MED: one problem, three severities (Network red "no phone can reach", Home/flyout amber "may not").
   A definite block is the error tone everywhere, worded "Devices can't connect".
4. MED: Settings "Start Gander when I sign in" shows on while saying "This switch is not saved".
5. MED: paused state still says "pairing is closed" twice and "Paired devices can reconnect" next to
   "No device can connect". One line in the hero.
6. MED: leftover jargon: login names ("alice@example.com's pixel-9"), "POWERPNT.EXE", model codes,
   "tailnet", "UDP", "list, preview, fetch", "Listener" heading, "on a new network node",
   "unknown token", "Pairing opened" without actor.
7. LOW: toast copy repeats its buttons; two stream toasts use "Deny" vs "Not now" for one decision.
8. LOW: devices-live banner run-on "· it can click and type in that window".
9. LOW: add-device manual box: Address larger than Name and Port.
10. LOW: share-folder dialog scrim too light in light theme.
11. LOW: empty-state title regular weight, body ~11.5 px: semibold title, 13 px body.
12. LOW: demo fixtures: both devices share one IP; lowercase "acme".
13. NIT: Last activity subtitle wraps; clamp to one line. Re-add the Oct 31 -> Nov 1 day-name test.
