# Design rulebook (2026-12-19)

Concrete rules distilled from the UI/UX canon, used by builders and reviewers of the new visual
direction. Sources in brackets. Numbers marked (~) are community summaries, not primary.

## A. Hierarchy and layout

1. Hierarchy from weight and colour before size: 2-3 text colours, 2 weights (400/500 body,
   600/700 emphasis); never below 400 for UI text. [Refactoring UI]
2. Spacing scale only: 4, 8, 12, 16, 24, 32, 48, 64, 96. No ad-hoc values. [Refactoring UI; M3 4dp; Fluent 4px]
3. Space between groups at least 2x the space inside a group. [Refactoring UI; Gestalt proximity]
4. One primary action per screen; secondary outline/tonal; tertiary text. Destructive red only
   when it is the primary action of a confirm. [Refactoring UI; Von Restorff]
5. A file row is one unit: icon, name, muted tabular metadata on one left edge. [Gestalt; Tidwell]
6. Use known conventions: breadcrumbs/back, long-press or right-click for context, settings by intent. [Jakob; Krug]
7. At most 7 choices at a decision point; Preview / Fetch / Stream as 3 equal options with the
   recommended one marked. [Hick; Cooper]
8. Frequent targets near the thumb or pointer and large; primary phone actions in the bottom half. [Fitts]

## B. Typography

9. Type ratio 1.2-1.25 (e.g. 12, 14, 16, 20, 24, 30); at most 5-6 sizes. [Bringhurst; Refactoring UI]
10. Body line height 1.4-1.5; headings 1.1-1.25. [Butterick]
11. Measure 45-75 characters; setting descriptions at most ~60. [Bringhurst; Butterick]
12. Tabular figures for sizes, times, progress, codes, counters. [Bringhurst; Butterick]
13. Large headings tracking -0.01 to -0.02em; rare all-caps labels +0.05em. [Refactoring UI]
14. One sans plus one mono. Body at least 14 px desktop, 14-16 sp Android. [Butterick; M3]

## C. Colour and depth

15. 8-10 shades per hue; neutrals tinted with the brand hue, picked by eye. [Refactoring UI]
16. One accent, at most ~10% of pixels; semantic colours only for meaning. [Refactoring UI]
17. Text at least 4.5:1; large text 3:1; icons, borders, focus rings 3:1. [WCAG 1.4.3, 1.4.11]
18. At most 3 elevation levels; in dark mode elevation is a lighter tone, not a shadow. [M3; HIG]
19. Shadows layered (2-3), small offsets, 4-8% opacity, tinted with the background hue, one light source above. [Comeau; Refactoring UI]
20. One radius family; nested radius = outer - padding. [M3 shape; Fluent 2]
21. Fewer borders: separate with space, tone or shadow; hairlines at about 8% at most. [Refactoring UI]

## D. Interaction and feedback

22. Visible feedback within 100 ms; response or progress within 400 ms. [Norman; Doherty; Nielsen]
23. Over 1 s: skeleton or spinner. Over 10 s: determinate progress, time left, Cancel. [Nielsen]
24. Actionable things look actionable (chevrons, button shapes, handles); never hover-only. [Norman]
25. Prefer undo to confirmation; confirm only the irreversible and name the object in the button. [Norman; Cooper]
26. Errors say what, why and next step, in place; codes only under Details. [Norman; NN/g]
27. Smart defaults with override. [Tesler; Cooper]
28. Respond on press; keep focus and scroll position when returning. [Freiberg]

## E. Motion

29. Micro 100-150 ms; components 150-250 ms; screens and sheets 250-400 ms; never over 500 ms. [Kowalski; Fluent 2; M3]
30. Ease-out for entering and reacting; never ease-in on UI. Android: `MotionScheme` springs
    (spatial for position/size, effects for colour/opacity). [Kowalski; M3 Expressive]
31. The more frequent, the less animation; keyboard-triggered actions near-instant. [Kowalski (~)]
32. Motion explains origin, destination or state; no decorative loops; animate transform and opacity. [M3; HIG]
33. Reduced motion: cross-fade or nothing. [WCAG 2.3.3; HIG]

## F. States

34. Empty state: icon or small illustration, one sentence, one primary action. [Refactoring UI; Tidwell]
35. Skeletons that match the final layout, shown only after ~300 ms. [Doherty; NN/g]
36. Offline/unreachable: persistent non-blocking banner, cached content stays browsable, say why. [NN/g]
37. End tasks well: clear success on fetch done and pairing. [Peak-end]

## G. Onboarding and trust

38. Onboarding: a 3-5 step wizard with progress, back and safe defaults; teach in context. [Tidwell; Krug]
39. Pairing is a visible ceremony: the same short code on both screens, approval on the host,
    naming the device and what it may access. [NN/g; Signal]
40. Security state always visible and honest: "being viewed" indicator in tray and window, kill
    switch one click away in a fixed spot. [NN/g; security.md]
41. Polish must never make an insecure default look safe. [Aesthetic-usability, Lidwell]

## H. Accessibility

42. Targets: Android at least 48 dp; desktop at least 24 px, 32-40 px for primary controls. [M3; WCAG 2.5.8]
43. Visible 2 px focus ring at 3:1; full keyboard path through the host UI. [WCAG 2.4.7, 2.4.11]
44. Never colour alone; 200% text scaling without clipping; labels on icon-only buttons. [WCAG 1.4.1, 1.4.4]

## Premium checklist (reviewers tick this against screenshots)

1. Every spacing and size on the 4/8 scale; group gaps at least 2x inner gaps.
2. One primary action per screen, found in a 3-second squint.
3. 2-3 text colours, 2 weights, type ratio held.
4. Numbers, sizes and codes tabular and right-aligned in lists.
5. Accent at most ~10%; semantic colours only for meaning; all text at least 4.5:1.
6. Consistent, correctly nested radii; layered tinted shadows; dark elevation by tone.
7. Empty, loading, error and offline designed for every main screen, each with one action.
8. "Being viewed" indicator and kill switch visible in every host screenshot during Stream.
9. Targets at least 48 dp phone / 24 px desktop; focus rings visible.
10. Frequent paths animate at 250 ms or less, nothing on keyboard actions, reduced motion checked.
