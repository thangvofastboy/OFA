# Phone app follows the computer's look

Status: plan reviewed 2026-11-30 (advisor 2 rounds; round-2 fix applied)
Path: full (new remote endpoint serving a user file; Android theming)

## Goal and scope

The Android app (OFA Remote) takes its look from the computer it is open on. The user asked for all four parts on
2026-11-30:

1. **Theme colours:** the desktop's resolved theme, after `[colors]` overrides and contrast.
2. **Style:** the desktop's refined style. The selected tab gets an accent edge, chips and sheets are rounded, and the
   active item is highlighted.
3. **Backdrop:** the desktop's backdrop picture becomes the app background, with a scrim so text stays readable.
4. **Corner radius:** the desktop's `corner_radius` scales the app's corner radii.

Today the phone has seven fixed dark themes (`Theme.kt` `THEMES`), picked in its own Theme dialog and stored by key in
prefs `look`. The desktop sends only terminal colours (`/api/terminal` `theme`).

Out of scope:
- per-pane or per-device desktop themes (the frontmost window's theme is used);
- animating the change;
- the PWA;

## Expected behaviour

- **Theme dialog:** a new first entry, "Follow the computer", is the default for new installs and after an update. It
  is selected unless the user had picked another theme before this update; that choice is kept.
- **Following:**
  - With "Follow the computer" on, opening a computer applies its look within one overview tick.
  - Switching computers applies the other computer's look.
  - Changing the theme on the desktop reaches the phone within a few seconds.
  - Picking a fixed theme turns following off.
- **Offline:** the last look received is kept per computer in prefs. Opening the app offline shows it, never the
  default navy.
- **Light themes:** a light desktop theme gives a light phone theme: Material `lightColorScheme`, status bar icons
  dark.
- **Style:**
  - The bottom tab dock's selected item gets a 2 dp accent edge on top, inset to its rounded shape, on top of today's
    `accentSoft` fill.
  - Chips, sheets, popups and the header pills use radii scaled by the desktop's `corner_radius` percent (0–200, with
    100 leaving today's dp unchanged).
- **Backdrop:**
  - When the desktop has `[backdrop] image`, the phone downloads a downscaled copy once per change and shows it behind
    the Home screen. The screen's surfaces sit on it at the desktop's `opacity`, so the picture shows through as on the
    desktop.
  - Without an image, there is no picture.
  - The terminal area keeps its own opaque background, so terminal text stays readable.
- **Example:** a desktop on "SaaS OFA" with a backdrop, opacity 0.75 and corner_radius 100. The phone shows that
  theme's background, surface and accent, the picture behind the overview and agents lists, and today's radii.

## Design

### Desktop

- **`look` in `/api/overview`:** built from the frontmost window, with no disk I/O on the UI thread.
  - `Op::Overview` (`remote/pump.rs:381`, UI thread) reads `view.theme` (`window.rs:382`, already resolved; never
    `Config::theme`, which reads theme files) and the window's config. It returns them in a typed `Answer` variant,
    never inside the JSON:
    - `light`;
    - the colours;
    - `corner_radius`;
    - the picture path, only when the window really shows a picture. A new `config::Backdrop::shown_image()`
      (translucent and an image set) holds that rule, and `window/backdrop.rs:53` uses it too;
    - `opacity`.
  - `AppBackend::overview` (HTTP thread) builds the JSON with a pure `look::of(...)` in a new `remote/look.rs`. It stats
    the picture path for `(path, mtime, len)` with a short cache, as claude-swap profiles do (`pump.rs:190-208`). The
    picture revision is a hash of those three.
  - Payload:
    - `revision`: a hex string, never a JSON number (org.json loses u64 precision);
    - `light`;
    - `colors`: `{background, surface, active, foreground, muted, subtext, primary, primary_wash, on_primary, danger,
      warning, good}` as `#rrggbb`, with `good` being ANSI green (palette[2]);
    - `corner_radius`;
    - `backdrop`: `{revision (hex), opacity}` or null.

    Under 1 KiB.
- **`GET /api/backdrop/<revision-hex>`:** the revision goes in the path, because the server drops query strings
  (`http.rs:338`). The path stays under 256 bytes. The route goes into the 405 list (`api.rs:491-518`).
  - Bearer token like the overview, with no terminal secret.
  - The handler checks the revision first, before any file read: a stale revision gives 409 `stale`. No picture gives
    204.
  - Re-encodes every time and never passes the original bytes through, so EXIF and GPS data never leave the computer.
    `to_rgb8()` before `JpegEncoder`. At most 1440 px on the long side. Quality 80, then 65, then 50, then refuse, to
    stay at or under 1 MiB.
  - Decoding splits from `backdrop::decode`: the same file and decode limits, a new pure `downscale_jpeg(path, side,
    budget)`, run on the HTTP thread, never the UI thread.
  - One build at a time, under a mutex: a second request while one builds gets 503 `preparing`.
  - A two-entry cache keyed by revision holds both successes and failures, so a broken picture is not decoded again on
    every request.
  - A picture that cannot be prepared (unreadable, undecodable, over the limits) answers 422 `unprepared` with fixed
    text ("The picture could not be prepared"). The real error, which carries the path, is only logged on the desktop.
  - The cache is read outside the build mutex, so a cached picture is served while another revision builds.
  - The overview and the route share one file-check cache, so their revisions agree.
  - The route matches by prefix, like `/last-reply` (`api.rs:443-449`), since `authorized()` matches exact paths.
- **Errors:** `remote::look::Error` (thiserror), with a transparent root variant. Its `Display` never includes the
  path.

### Android

- **`Theme.kt`:**
  - `DarkTheme` becomes `AppTheme` with a `light` flag. `THEMES` stays.
  - A `Look` model (`Models.kt`) holds the payload.
  - `Palette.follow(look)` builds an `AppTheme` from the payload:
    - canvas, card, raised and text come from background, surface, active and foreground;
    - muted is subtext;
    - accent is primary, accentSoft is primary_wash;
    - `onAccent` becomes a constructor field, from on_primary;
    - bad is danger, warn is warning, good is good;
    - `line` is a mix of surface and foreground, like the desktop's hairline at 12%.
  - `AppTheme.on(fill)` picks the text or the canvas by luminance, so it works on light themes.
  - `onTertiary` and `onError` come from `on(...)`, not hard-coded white.
  - `OfaTheme` picks `lightColorScheme` or `darkColorScheme` from `light`.
  - A `SideEffect` sets `isAppearanceLightStatusBars` and the navigation bar to match. It is wired in all three
    activities (`MainActivity.kt:75`, `Share.kt:273`, `ChatBubble.kt:152`), which fix `SystemBarStyle.dark` today.
- **`Palette` is shared by the whole process** (main app, Share and the chat bubble):
  - It keeps `shown: String?`, the revision of the look it currently shows, and applies a look whenever the wanted one
    differs.
  - The wanted look is the open computer's when the app has one, else the last applied look.
  - `load()` (called by all three activities) reads the `theme` pref. For `follow` it applies `look.last`, never navy,
    so opening Share or the bubble never repaints the main app.
  - `choose(follow)` immediately applies the saved look of the open computer, or `look.last`.
- **Prefs `look`:**
  - `theme`: absent or `"follow"` means follow. An explicit saved key, including an explicit navy, is kept on upgrade.
  - `look.<origin>`: the last payload JSON per computer, at most 4 KiB.
  - `look.last`: the last applied payload, used at app start.
  - `backdrop.<origin>`: the cached picture's file name, always `backdrop-<hash(origin)>.jpg` (defined in P2.T1).
  - `Store.remove(origin)` and unpairing delete `look.<origin>`, `backdrop.<origin>` and the file.
- **Radii:** a `Radii.scale(percent)` helper. Every hard-coded `RoundedCornerShape` in `Glass.kt`, `Chrome.kt`,
  `Overview.kt`, `Connect.kt` and `OfaTheme.Shapes` goes through it. A pill stays a pill.
- **Dock accent:** in `GlassTabs` (`Chrome.kt:271`), the selected item gets a 2 dp accent bar at the top, inset by the
  item's radius.
- **Backdrop:**
  - `Api.backdrop(revisionHex): ByteArray?`:
    - a bounded bytes GET, 1 MiB cap, 20 s read timeout;
    - 204 gives null;
    - temporary failures (503, timeout, IO error) are retried with backoff (2 s, 8 s, 30 s) and never mark the
      revision failed;
    - only the server's permanent failure, 422 `unprepared`, marks that revision failed, in memory only;
    - at most one download per computer at a time, so overview ticks never start a second one;
    - it bypasses `guarded`, so a missing picture never shows "needs update".
  - Stored in `cacheDir/backdrop-<hash(origin)>.jpg`. A missing file (Android cleared the cache) is fetched again.
  - Decoded with `BitmapFactory` and `inSampleSize` to the screen size, off the main thread.
  - Layering mirrors the desktop's `Fill` rules (`backdrop.rs:178-242`):
    - the picture is drawn under everything;
    - the `Scaffold` and ground are `canvas` at `opacity`, not opaque `canvas` (`Home.kt:474-475` today);
    - panels are their colour at `opacity`;
    - marks (selected and hovered) are at `opacity²`;
    - nothing translucent is stacked on another translucent layer.
  - The terminal area stays opaque.
- **Apply point:** `Home.kt` where `overview` is set (`:240` live and `:287` polled). When following, it compares
  `look.revision` with `Palette.shown` and applies the look, then fetches the picture when its revision is new and not
  failed.

## Risks

- **Privacy:**
  - The picture is the user's file, served only to paired phones with a valid token.
  - Only a downscaled JPEG leaves the computer, and the path is never sent.
  - Same exposure as the overview.
- **Readability:** a bright picture or a light theme can lower contrast. The surfaces keep the desktop's opacity, and
  the terminal stays opaque.
- **Light theme on Android:** status and navigation bar icons must flip, and the existing views were only tested dark.
  Native QA covers each screen in a light theme.
- **Feed size:** `look` is added to every overview tick, under 1 KiB.
- **Compatibility:**
  - An old phone ignores `look`.
  - A new phone on an old computer sees no `look` and keeps its own theme; "Follow the computer" falls back to the
    saved look, or navy.

## Testing

- **Desktop:**
  - `look::of` for every builtin theme: valid hex, light flag right, revision stable and changing with the theme, the
    radius and the picture.
  - No `backdrop` entry when the window is opaque, even with an image set.
  - The backdrop route:
    - auth;
    - 204 with no picture;
    - 409 `stale` checked before any read;
    - 503 while another build runs;
    - a failure cached, with no second decode;
    - the size cap and its quality steps;
    - `image/jpeg`;
    - an error body that never contains the path;
    - EXIF never copied.
  - JPEG downscale bound on a large test image generated in a temp dir.
- **Android JUnit:**
  - `Look` parsing, including garbage.
  - `Palette.follow` mapping and light flag.
  - `Radii.scale` at 0, 50, 100 and 200.
  - The prefs round trip per origin.
- **Gates:** `just format`, `just ci`, `just lint-linux`; `./gradlew testDebugUnitTest lintDebug assembleRelease`.
- **Native QA:**
  - Phone on two computers with different themes, one light.
  - With and without a backdrop.
  - Offline start.
  - Picking a fixed theme turns following off.

## Phases

| Id | Files | Work | Critical | Worker | Reviewer |
|---|---|---|---|---|---|
| P1.T1 | remote/look.rs (new), remote/pump.rs (Op/Answer, AppBackend::overview), config/colors.rs (`light()` visibility), config/backdrop.rs (`shown_image`), window/backdrop.rs, tests | look payload | no | opus medium | opus high |
| P1.T2 | remote/api.rs, remote/http.rs, remote/pump.rs (Op + AppBackend method), backdrop.rs (split decode), new remote/look/picture.rs, tests | /api/backdrop/<rev> | yes (serves a user file) | opus high | opus high + advisor |
| P2.T1 | Theme.kt, Models.kt, Store.kt, the unpair flow (Api.unpair caller, Settings), MainActivity.kt, Share.kt, ChatBubble.kt, tests | AppTheme, light scheme and bars, shared Palette state, persistence, follow | no, but wide | opus medium | opus high |
| P2.T2 | Glass.kt, Chrome.kt, Overview.kt, Connect.kt, Home.kt, Api.kt | radii scale, dock accent, picture fetch and layering | no | opus medium | opus high |

P1.T1 comes first, since it fixes the payload. P1.T2 and P2.T1 then run in parallel (desktop and Android files). P2.T2
follows P2.T1.
