# Plan: Android client in Slate & Signal (2026-12-19)

Spec: [../design/2026-12-19-slate-and-signal.md](../design/2026-12-19-slate-and-signal.md) sections 3
and 5, rulebook [../design/2026-12-19-elevate/rulebook.md](../design/2026-12-19-elevate/rulebook.md).

Facts checked on the dev machine: BOM 2026.06.01 resolves `material3` 1.4.0 and Compose 1.11.4.
`MotionScheme` is a public interface and `MaterialTheme(..., motionScheme, ...)` is public, but
`MotionScheme.standard()/expressive()` are internal, so Gander defines its own scheme.
`SharedTransitionLayout` is stable in animation 1.11.4. Inter's static TTFs carry `tnum`.

Environment for every command (from `client/android`): `JAVA_HOME` = JDK 17, `ANDROID_HOME`,
`GRADLE_USER_HOME` set as in CLAUDE.md. **GATE** = `./gradlew --no-daemon --offline
:app:compileDebugKotlin :app:testDebugUnitTest :app:assembleDebugAndroidTest :app:lintDebug` is
BUILD SUCCESSFUL (drop `--offline` only for the first run after adding a dependency). Commits:
Conventional, scoped, owner identity, no AI attribution lines.

## A1 Theme and tokens

1. Mechanical rename first, own commit, all of `src/`: on `GanderColors` `accent->live`,
   `onAccent->onLive`, `accentText->liveText`, `accentContainer->liveContainer`,
   `onAccentContainer->onLiveContainer`. No visual change.
2. New teal `accent`, `accentContainer`, `onAccentContainer` (= text-1); every value from spec 3.1;
   `bad`/`danger` take `danger`; dark `onDanger = #0e1417`; keep ok/warn/bad containers.
3. M3 roles: `secondary = accent`, `secondaryContainer = accentContainer`, `tertiary = live`,
   `tertiaryContainer = liveContainer`.
4. Fonts in `res/font/`: `inter_regular.ttf`, `inter_medium.ttf`, `inter_semibold.ttf`,
   `jetbrains_mono_regular.ttf`, `jetbrains_mono_medium.ttf` (the NL cut, no ligatures).
5. Typography roles: display* and headlineLarge/Medium = Display 32/40/600 (-0.64sp);
   headlineSmall, titleLarge = Title 22/28/600 (-0.22sp); titleMedium = Heading 16/24/600;
   titleSmall = Body strong 15/22/500; bodyLarge/Medium = Body 15/22/400; bodySmall, labelSmall =
   Caption 12/16/500 (+0.24sp); labelLarge/Medium = Label 13/18/500 (+0.13sp). `GanderTypography`:
   mono JBM 13/18; sas JBM Medium 48/56 tnum; sasSmall 32/40; section = Label; tag = Caption; new
   `numeric` (bodyMedium + "tnum"), `captionNumeric` (bodySmall + "tnum").
6. Shapes: extraSmall/small 8, medium 12, large 16, extraLarge 28; `GanderShape` Chip/ChipSmall/Tag 8,
   Tile 12, TileLarge/Banner/Panel/Card 16, Key 12, new `Pill` 50%. Spacing `Gutter` 16, new
   `GutterTablet` 24, `Row56`.
7. New `ui/theme/Motion.kt`: `isReducedMotion()` (moved from `Progress.reducedMotion`),
   `GanderMotionScheme : MotionScheme` (spatial springs damping 0.8 stiffness 800/380/200; effects
   damping 1.0 stiffness 3800/1600/800), `ReducedMotionScheme` (spatial `snap()`, effects
   `tween(100)`), `GanderDurations` Micro 100, Component 200, Screen 300; passed to `MaterialTheme`.
8. Splash: `androidx.core:core-splashscreen` 1.2.0 (fall back to 1.0.1 if it needs a newer
   compileSdk); `Theme.Gander.Starting`; `installSplashScreen()`; `gander_window_bg` `#F4F6F7` /
   night `#0E1417`.
9. JVM `ContrastTest`: WCAG ratios from ARGB; text-1/2/3, accent, semantic >= 4.5 on bg; onLive on
   live >= 4.4, both themes.
- Accept: GATE; 5 files in `res/font`.

## A2 Component kit

- Selection (chips, ListRow, Segmented) moves from orange to `surface3` + text; sticky KeyCap
  `primary`/`onPrimary`; KeyCap min 48 dp; `GanderButton` pill shape, titleSmall, animated press
  colour from the motion scheme; ActionPanel keeps its signature, loses the 2 dp orange border
  (surface1 + 1 dp outline + ink "Suggested" tag); EmptyState Lens 48 dp, one sentence, one button.
- New `Skeleton.kt` (`Shimmer`, static under reduced motion; `DelayedSkeleton(300ms)`), new
  `Haptics.kt` (`rememberGanderHaptics()`: longPress, confirm, tick, reject). No `.sp` in components.
- Accept: GATE; no `.sp` under `ui/components`; ComponentsTest unchanged.

## A3 Screenshot harness

- Roborazzi 1.82.0 + Robolectric 4.18.1; screenshots run at `sdk=34` (Robolectric needs JDK 21 for
  35/36; the machine has 17). `robolectric.properties`: `sdk=34`, `application=android.app.Application`.
  `@GraphicsMode(NATIVE)`. Plugin in root and app build files; `unitTests.isIncludeAndroidResources`;
  output `src/test/screenshots`. If the plugin fails on AGP 9.5, use system properties
  `roborazzi.test.record`/`verify` from Gradle properties instead.
- One parameterised class per screen over {phone w411dp-h891dp-xxhdpi, tablet w840dp-h1200dp-xhdpi}
  x {light, dark}: Hosts, Shares, Browser, FileSheet, FileDetail, Stream, AddHost, Settings, Storage,
  HostDetails, AboutUpdates, Lock, with sample data; empty, loading and error where available.
- Accept: `:app:recordRoborazziDebug` writes the PNGs; `:app:verifyRoborazziDebug` passes; GATE.
  Plain `testDebugUnitTest` (CI) neither records nor compares.

## A4 Navigation motion and shell

- `GanderNavHost.kt`: shared-axis X for depth (slide 30 dp + fade, 300 ms, mirrored on pop);
  fade-through for top-level; reduced motion = 100 ms fade. Manifest
  `enableOnBackInvokedCallback="true"`. Nav indicator `accentContainer`, downloads badge `accent`.
  Bottom bar in `AnimatedVisibility`.
- Accept: GATE; ShellChromeTest unchanged.

## A5 Hosts and browser

- Hosts: `LargeTopAppBar` + `exitUntilCollapsedScrollBehavior`, "Your computers"; host cards r16,
  presence; empty state.
- Browser: collapsing bar with breadcrumb; 64 dp rows, 40 dp tile r12 with the image clipped to the
  same shape; metadata `captionNumeric`; folder change in direction-aware `AnimatedContent`;
  `animateItem()` on keyed items; selection to surface3, radio/check tints to primary;
  `DelayedSkeleton` replaces skeleton + bar (one loading signal); pull-to-refresh on the empty path;
  haptics on long-press select and refresh.
- Copy changes go through string resources and update the tests that read literals.
- Accept: GATE; no `.sp` in hosts/browser; screenshots of Hosts, Browser, Shares.

## A6 File sheet

- Header shows the real thumbnail when available. Three `ModeOptionRow`s (`selectable`,
  `Role.RadioButton`) keep `FileSheetTags.action(a)` and `enabled`, show who does the work, and a
  "Suggested" tag. Initial selection = `plan.default`; one full-width run button
  (`file-sheet-run`), `live` container when Stream is selected; haptic tick on choose.
- `FileSheetTest`: tap option then the run button, same assertions; add
  `theRunButtonUsesTheSuggestedActionByDefault`.
- Accept: GATE; FileSheet screenshots.

## A7 Thumbnail to preview

- `SharedTransitionLayout` around the NavHost with composition locals for the scopes; key
  `thumb:$hostId:$shareId:$path` on row/grid tile and the preview's first frame; Coil
  `placeholderMemoryCacheKey` from `thumbMemoryKey(ref)`. Dismiss the sheet before navigating.
  Preview chrome fades, auto-hides after 3 s.
- Accept: GATE; PreviewViewersTest and ThumbnailsTest unchanged; `thumb-<path>` tag kept.

## A8 Stream viewer

- Floating pill toolbar (surface at 88%) keeping `StreamTags.TOP_BAR`, live dot + elapsed in
  `numeric`, End in danger; auto-hide after the accessibility-recommended timeout (3 s base),
  suspended while the keyboard bar or a dialog is open; `autoHideChrome` parameter (tests pass
  false); haptic confirm on end; no `.sp`.
- Accept: GATE.

## A9 Pairing, settings, storage, about, lock, licences

- Pairing step indicator, grouped code in `sas`, success moment + haptic. Settings/Storage/About
  grouped 56 dp rows, Label headers in text3; radios primary; pinned and offer accents to teal.
- New `LicencesScreen` (route `settings/licences`, `UpdateTags.LICENCES` row on About) showing the
  font licences from `assets/licenses/`.
- Lock: Lens, name, calm layout. Update literal-reading tests with any copy change.
- Accept: GATE; screenshots of these screens.

## A10 Tablet list-detail

- List-detail and rail from Medium width up; list 360 dp (Medium) / 400 dp (Expanded); gutter 24;
  detail pane `AnimatedContent`. No `material3-adaptive`.
- Accept: GATE; tablet screenshots.

## Final sweep

- No `.sp` outside `ui/theme`; `./gradlew --no-daemon assembleDebug testDebugUnitTest lintDebug
  assembleDebugAndroidTest`; `cargo xtask check-elf-alignment`; `cyclonedxSbom` + `cargo xtask sbom --check`.

## Risks / not verifiable here

- androidTest runs, `e2e-android`, motion feel, predictive back, splash, haptics, TalkBack timeouts
  need a device or emulator (owner). Robolectric renders at sdk 34. Shared elements do not cross
  the bottom sheet window. lintDebug aborts on error: fix, never baseline. Fonts add about 1.8 MB.
