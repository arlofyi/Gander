# Android UI audit (2026-12-19)

Read-only audit of `client/android` before the new visual direction.

## Stack

- Compose BOM 2026.06.01 (Compose 1.11.4), AGP 9.5, Kotlin 2.4.21, compileSdk/targetSdk 36, pinned
  so it does not need compileSdk 37 (`libs.versions.toml`). Compose 1.12, Navigation 2.10 and Coil 3.6
  are off-limits until that bump.
- Fixed palette mapped onto M3 roles (`theme/Theme.kt`), dynamic colour off (owner decision), dark
  follows the system. System Roboto plus `FontFamily.Monospace` (`theme/Type.kt`). No `MotionScheme`.
- Shapes 6/8/12/16/28 (`theme/Shape.kt`). Edge-to-edge on, no splash-screen API.
- Navigation Compose 2.9.8, string routes (`navigation/GanderNavHost.kt`), default transitions.
  Folder changes happen inside `BrowserViewModel`; back is a `BackHandler` in `BrowserScreen.kt`.
- Adaptive: `calculateWindowSizeClass` drives a hand-rolled rail and list-detail only at Expanded
  width (`shell/ListDetail.kt`, `shell/AppShell.kt`).
- Animation: one `AnimatedVisibility` (stream keyboard), Coil crossfade, the progress bar.
  Reduced motion detected in `components/Progress.kt`.
- Haptics: one call (stream long-press). Coil 3.5 with a custom thumbnail fetcher (good).
- 58 inline `.sp` overrides bypass the type scale.

## Shortfalls, by impact

1. No screen transitions.
2. Folder navigation snaps; no direction, no predictive back.
3. List items jump on select, sort, filter, load-more.
4. Previews open blank although the thumbnail is cached.
5. File sheet header shows a type glyph even when a thumbnail exists.
6. Generic type: Roboto plus 58 hand-set sizes.
7. Static skeleton stacked with a progress bar (two loading signals).
8. Bottom bar pops in and out.
9. Top bars do not respond to scroll.
10. Stream top bar always opaque and visible; key caps 38 dp (below 48 dp).
11. Haptics missing on long-press select, mode choice, refresh, pairing success, stream end.
12. Pull-to-refresh never spins on the empty-state refresh path.
13. Tablet layout rigid: Expanded only, fixed list width, no pane transition.
14. Details: thumbnail clip 8 dp inside a 10 dp tile; action panels have no press feedback; the
    default panel's 2 dp orange border is heavy.
15. Flat empty and first-run screens; no splash continuity.

## Offscreen rendering

- JDK 17 and the Android SDK (platform 36) are present on the Linux dev machine; no emulator or AVD.
- `./gradlew --no-daemon :app:compileDebugKotlin` builds.
- No screenshot tests and no `@Preview`s yet. Plan: Roborazzi on Robolectric (`@GraphicsMode(NATIVE)`)
  capturing the stateless `*Content` composables with the `sharedTest` fakes. First run needs network.

## Tests a redesign must keep green

- 17 `*Tags` objects; androidTest makes about 175 tag lookups, 135 text lookups and 25
  content-description lookups (e.g. `shell-nav-*`, `file-sheet-action-<wire>`, `thumb-<path>`,
  `StreamTags.MODE_TOGGLE` on the unselected segment). Keep tags; change copy only through string
  resources and update the tests that read literal text.
- `ShellChromeTest` (JVM) pins `shellChrome()` route logic.
- `e2e-android` fixture tests need an AVD (not on the Linux machine).
