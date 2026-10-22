# Liquid Glass UI & Theme Suite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Modernize OFA Desktop and Remote PWA with a Liquid Glass Dark Mode design language, 6 trending & retro themes, softer corner radii, enhanced breathing room, dynamic glass animations, and a quick sidebar view switcher (List, Card, Compact).

**Architecture:** 
- In Desktop Native: add 6 built-in themes to `Theme::BUILTIN_NAMES` in `config/theme.rs`, soften `corners` radii in `config.rs`, add glass hover illumination and active tab breathing glow in `window/tab_strip.rs`, and add a 1-click Quick View Switcher button/popover on the sidebar header in `sidebar/render.rs`.
- In Remote PWA: expand `app.js` with new theme palettes and haptic feedback, and redesign `app.css` using modern glassmorphism (floating pill dock, glass cards, ambient backdrop, and micro-interactions).
- In User Environment: deploy standalone Ghostty theme files to `~/.config/herdr/themes/` and configure `config-gpui.local.toml` with backdrop blur, tiles status icons, and relaxed paddings.

**Tech Stack:** Rust, GPUI, Vanilla CSS (Glassmorphism, backdrop-filter, CSS custom properties), Vanilla JavaScript (PWA, Web Haptics, CSP compliant).

**Spec:** `docs/superpowers/specs/2026-10-22-liquid-glass-ui-themes-design.md`

## Global Constraints

- File size limit: 1,000 lines. No Rust or web file may exceed it (`just check-file-size`).
- Every built-in theme in `Theme::BUILTIN_NAMES` must have a unique 24-bit RGB background and valid ASCII name.
- No external CDN or web dependencies in PWA assets (`CSP` restricts to self).
- GPUI animations run on the render thread without blocking UI or doing I/O.
- Keep dependency direction from UI to client to protocol.

## Review Focus

1. Built-in theme name collision or non-unique background: verified by `every_builtin_name_is_unique_loads_and_is_plain_ascii` and `the_added_builtins_have_distinct_backgrounds`. Owned by Task 1.
2. Layout radii changes breaking test expectations: verified by existing sidebar layout test suite. Owned by Task 2.
3. Quick view switcher mode switching: verifies switching between List, Card, and Compact modes updates `window.config.layout.mode` and rerenders properly. Owned by Task 4.
4. PWA mobile viewport overflow on narrow screens: tested in responsive layout with safe area insets. Owned by Task 6.
5. Missing i18n keys for new palettes: verified across both `en` and `vi` translations. Owned by Task 5.

---

### Task 1: Built-in Theme Suite in Rust Config

**Files:**
- Modify: `crates/ofa/src/config/theme.rs`
- Test: `crates/ofa/src/config/tests/builtin_names.rs`

**Interfaces:**
- Produces: 6 new variants in `Theme::BUILTIN_NAMES` and their corresponding branches in `Theme::builtin(name)`:
  - `"Deep Ocean Glass"` (`bg: 0x08131d`, `fg: 0xd8f3f8`)
  - `"Kanagawa Wave"` (`bg: 0x1f1f28`, `fg: 0xdcd7ba`)
  - `"Vesper"` (`bg: 0x101010`, `fg: 0xffffff`)
  - `"Material Oceanic"` (`bg: 0x263238`, `fg: 0xeeffff`)
  - `"Retro Synthwave 84"` (`bg: 0x241b2f`, `fg: 0xfdfdfd`)
  - `"Retro Amber CRT"` (`bg: 0x121008`, `fg: 0xffb000`)

- [ ] **Step 1: Run existing theme tests to verify baseline**

Run: `cargo test -p ofa --lib config::tests::builtin_names`
Expected: PASS with 11 original built-in themes.

- [ ] **Step 2: Add 6 themes to `Theme::BUILTIN_NAMES` and `Theme::builtin(name)` in `crates/ofa/src/config/theme.rs`**

Add the 6 theme names to `BUILTIN_NAMES` array:
- `"Deep Ocean Glass"`
- `"Kanagawa Wave"`
- `"Vesper"`
- `"Material Oceanic"`
- `"Retro Synthwave 84"`
- `"Retro Amber CRT"`

Add the match arms in `Theme::builtin(name)` with their distinct backgrounds and 16-color ANSI palettes.

- [ ] **Step 3: Run tests to verify all 17 themes load and have unique backgrounds**

Run: `cargo test -p ofa --lib config::tests::builtin_names`
Expected: PASS.

---

### Task 2: Softer Native Window Corner Radii

**Files:**
- Modify: `crates/ofa/src/config.rs`
- Test: `cargo test -p ofa --lib sidebar::layout_tests`

**Interfaces:**
- Updates constants in `pub(crate) mod corners`:
  - `PANEL`: changed from `12.` to `16.`
  - `CONTROL`: changed from `8.` to `10.`
  - `SMALL`: changed from `4.` to `6.`

- [ ] **Step 1: Update corner constants in `crates/ofa/src/config.rs`**

Set `PANEL = 16.`, `CONTROL = 10.`, `SMALL = 6.`.

- [ ] **Step 2: Run layout tests to ensure no regressions**

Run: `cargo test -p ofa --lib sidebar::layout_tests`
Expected: PASS.

---

### Task 3: Tab Strip Hover Illumination & Active Breathing Glow

**Files:**
- Modify: `crates/ofa/src/window/tab_strip.rs`
- Test: `cargo test -p ofa --lib window::tab_strip`

**Interfaces:**
- Consumes: `self.fill()`, `self.theme`, `selected`, `active`.
- Produces:
  - Inactive tab hover background illumination: `.hover(|tab| tab.bg(self.fill().over(self.theme.surface, self.theme.active)))`
  - Active tab bottom border indicator with subtle glow / accent highlight.

- [ ] **Step 1: Implement hover illumination and active indicator in `crates/ofa/src/window/tab_strip.rs`**

In tab item construction (around lines 255-265):
Add `.hover(...)` state for smooth background highlight, and add `.when(selected, |tab| tab.border_b_2().border_color(rgb(self.theme.primary())))`.

- [ ] **Step 2: Run tab strip tests**

Run: `cargo test -p ofa --lib window::tab_strip`
Expected: PASS.

---

### Task 4: Sidebar Quick View Switcher (List, Card, Compact)

**Files:**
- Modify: `crates/ofa/src/sidebar/render.rs`
- Modify: `crates/ofa/src/i18n/vi/chrome.tsv` (or sidebar keys)
- Test: `cargo test -p ofa --lib sidebar::render`

**Interfaces:**
- Produces: A compact icon button on the sidebar header (beside company switcher or search header) that toggles or opens a quick view mode selector:
  - List: `LayoutMode::Classic { density: Density::Comfortable, style: Style::Rounded }`
  - Card/Grid: `LayoutMode::Orca`
  - Compact: `LayoutMode::Classic { density: Density::Compact, style: Style::Rounded }`
- Updates `window.config.layout.mode` on selection and persists via config edit.

- [ ] **Step 1: Add quick view switcher component in `crates/ofa/src/sidebar/render.rs`**

Implement a compact view mode toggle button in the sidebar header with visual icon (e.g. list, cards, compact).

- [ ] **Step 2: Verify view switching updates layout mode**

Run: `cargo test -p ofa --lib sidebar::`
Expected: PASS.

---

### Task 5: PWA New Theme Palettes & Haptics in JavaScript

**Files:**
- Modify: `crates/ofa/assets/remote/app.js`

**Interfaces:**
- Produces:
  - New palette entries in `PALETTES`:
    - `ocean: "#00d2ff"`
    - `kanagawa: "#7e9cd8"`
    - `vesper: "#ffc799"`
    - `oceanic: "#80cbc4"`
    - `synthwave: "#f92aad"`
    - `retro_amber: "#ffb000"`
  - Localization strings in `TEXT.en` and `TEXT.vi`:
    - `pal_ocean`, `pal_kanagawa`, `pal_vesper`, `pal_oceanic`, `pal_synthwave`, `pal_retro_amber`.
  - Haptic touch feedback: `if (navigator.vibrate) navigator.vibrate(20)` on tab changes and action buttons.

- [ ] **Step 1: Add palette entries and i18n text strings in `crates/ofa/assets/remote/app.js`**

Add the 6 palette definitions to `PALETTES`.
Add translation keys to both `TEXT.en` and `TEXT.vi`.

- [ ] **Step 2: Add light haptic vibration trigger on tab clicks and actions**

Invoke `navigator.vibrate(20)` on tab and button clicks when supported.

---

### Task 6: PWA Glassmorphism Redesign in CSS

**Files:**
- Modify: `crates/ofa/assets/remote/app.css`

**Interfaces:**
- Produces:
  - CSS palette selectors for all new palettes.
  - Floating Pill Dock navigation: `.tab` bar with `border-radius: 9999px`, `backdrop-filter: blur(20px)`, and glass outline.
  - Floating Glass Cards: `.card`, `.tile`, and `dl` with `--r: 16px`, semi-transparent background, thin glass border (`border: 1px solid rgba(255,255,255,0.08)`), and soft ambient shadows.
  - Live dot breathing pulse animation: `@keyframes live-pulse`.

- [ ] **Step 1: Define CSS variables for all new palettes**

Configure palette variables in `crates/ofa/assets/remote/app.css`.

- [ ] **Step 2: Apply glassmorphism styling to header, nav dock, tiles, and cards**

Add glass backdrop filters, subtle light borders, rounded pill tabs, and smooth transitions.

- [ ] **Step 3: Verify line count and formatting**

Ensure `crates/ofa/assets/remote/app.css` remains well under the 1,000 line limit (`just check-file-size`).

---

### Task 7: Deploy Local User Config & Theme Files

**Files:**
- Create:
  - `~/.config/herdr/themes/Deep Ocean Glass`
  - `~/.config/herdr/themes/Kanagawa Wave`
  - `~/.config/herdr/themes/Vesper`
  - `~/.config/herdr/themes/Material Oceanic`
  - `~/.config/herdr/themes/Retro Synthwave 84`
  - `~/.config/herdr/themes/Retro Amber CRT`
- Modify: `~/.config/herdr/config-gpui.local.toml`

**Interfaces:**
- Ghostty-compatible theme format for all 6 themes.
- Updated `config-gpui.local.toml` settings activating:
  - `theme = "Deep Ocean Glass"`
  - `[backdrop] opacity = 0.85, blur = true`
  - `[terminal] padding_x = 12.0, padding_y = 10.0`
  - `[sidebar] gap = 8.0, row_padding = 5.0`
  - `status_icons = "tiles"`
  - `colorful_icons = true`

- [ ] **Step 1: Write Ghostty theme files to `~/.config/herdr/themes/`**

Generate each theme file with its background, foreground, cursor, and 16 palette entries.

- [ ] **Step 2: Update `~/.config/herdr/config-gpui.local.toml`**

Apply the new theme, backdrop translucency, and padding overrides.

- [ ] **Step 3: Run full workspace test suite**

Run: `cargo test -p ofa`
Expected: All tests PASS.
