# Refined native look (direction A)

Status: plan reviewed 2026-11-30 (advisor 2 rounds; round-2 fix applied)
Path: full (shared UI files, HerdrWindow field)

## Goal and scope

The user picked direction A, "Refined native", on 2026-11-29: keep the layout and make it look more modern. Most of A
already exists as options. On 2026-11-30, with the user's approval, the user's own config now turns those on:
`interface = "app"`, `[panes] focus_ring`, `dim_unfocused` and `corner_radius = 100`.

This plan covers three pieces of code:

1. **Drawers:** rounded leading corners and one shared panel and scrim helper for all three right-side drawers: Clean
   up, Claude session, and the orchestrator popup behind Notes, Project and seven more. Each draws its own square panel
   today.
2. **Right bar:** an active state for the item whose drawer is open. Today there is hover only.
3. **App-interface tabs:** the selected tab's 2 px accent edge moves from the bottom to the top, inset so it never runs
   past the pill's rounded corners.

Dropped after the advisor review:
- Status-bar icons. They change chip widths and layout tests, and the suggested chips already have icons.
- A glow around the focus ring. GPUI's outline quad is a hard band, not a soft glow.

Out of scope:
- direction C;
- glass panels;
- sidebar geometry;
- browser page tabs, which draw no accent bar today;
- the Terminal interface, which keeps its look.

## Expected behaviour

- **Opening any of the three drawers:**
  - It slides in as today.
  - Its left corners are rounded with `corners::panel()` and its right edge stays square against the right bar.
  - The hairline border, shadow and the 0.32 scrim are unchanged, and so are click-to-close, widths and
    `debug_selector`s.
  - Children are not clipped to the radius (GPUI masks are rectangles). Today no drawer child has a background at its
    left corners, and that stays so.
- **Right bar:**
  - The open drawer's item shows an active background (`primary_wash()`, icon tinted `text_on(wash)`) and a 2 px accent
    bar on its left edge.
  - Closing the drawer, or opening another, moves or clears it.
  - Hovering the active item keeps its active background. The hover colour applies only to inactive items.
  - The button stays 40×40.
- **Unfocused-pane veil (`dim_unfocused`):** with a translucent window (a `[backdrop]` picture at opacity below 1) the
  veil's alpha is `VEIL_ALPHA * fill().mark()`, so the picture still reads behind unfocused panes. An opaque window
  keeps today's 0.38. Paint only, in `window/pane_dim.rs`; no bounds change.
- **App-interface tabs:**
  - The selected tab of each group, the same set that gets the bar today, draws the 2 px accent bar at the top.
  - The bar is inset by `APP_TAB_RADIUS` on both sides, so it stays inside the curve.
  - The Terminal interface keeps the bottom bar.
  - Tab sizes and gaps are unchanged.

## Design

- **Shared drawer helpers in `popup_style.rs`:**
  - `drawer_panel<E: Styled>(e, theme) -> E` gives `bg(surface)`, `border_l_1` hairline, `shadow()`,
    `rounded_tl(panel())` and `rounded_bl(panel())`.
  - `pub const SCRIM: Hsla = hsla(0, 0, 0, 0.32)`.
  - Used by `window/cleanup_drawer.rs` (~:741, scrim ~:822), `window/claude_drawer/render.rs` (~:385, scrim ~:457) and
    `window/orchestrator_popup.rs` (:49-63, scrim :125). That last one replaces its "square corners" comment with the
    reason it is now rounded.
- **Right-bar state:**
  - `HerdrWindow` gains `drawer_item: Option<crate::config::RightBarItem>`, sorted among the fields.
  - `open_drawer` (`right_bar.rs:62-69`) sets it to the clicked item, but only after the popup has really opened:
    `self.open_orchestrator_popup(..); if self.orchestrator_popup.is_some() { self.drawer_item = Some(item) }`.
    `open_orchestrator_popup` itself closes a popup from another workspace (`orchestrator/tab.rs:239-241`), which
    clears the field, and it can return early.
  - `close_orchestrator_popup` clears it.
  - The orchestrator path needs the field, because nine items share one popup and its state cannot tell them apart.
  - `right_bar::active_item(&self)` returns `Item::Cleanup` while `cleanup_drawer.is_some()`, `Item::Claude` while the
    Claude drawer is open, and otherwise `drawer_item` while the orchestrator popup is open.
  - Both struct literals get the field: `window/construct.rs:273` and the test fixture `sidebar/layout_tests.rs:517`.
- **Right-bar button:** `.relative()`, with an absolute 2 px left bar child when active. The hover is conditional.
- **Tab accent:** in `window/tab_strip.rs:283-293`, when the interface is App the bar uses `.top_0()`,
  `.left(px(APP_TAB_RADIUS))` and `.right(px(APP_TAB_RADIUS))`; otherwise it stays as today. No `overflow_hidden`. A
  `slot.selector("tab-accent")` is added for tests, unique per group like the tab selectors (`tab_strip.rs:255`). `tab_width()` is untouched.
- **File sizes:**
  - `tab_strip.rs` is 970 lines and gains about 8, so it stays under 1,000.
  - `window/render.rs` is not edited.

## Risks

- Corner rounding is visual only. A future drawer row with a background at its left edge would square the corner.
  Noted in a comment on `drawer_panel`.
- `drawer_item` can go stale if a drawer closes through a path that skips `close_orchestrator_popup`. The test covers
  every close path the code has: X, scrim, Escape, the right-bar toggle, and opening another drawer.
- Native look needs screenshots in light and dark themes before merge.

## Testing

- **New `window/right_bar/tests.rs`:**
  - `active_item` is right for Clean up, Claude, and each orchestrator item.
  - It is cleared on every close path.
  - It moves when one drawer opens over another.
  - The same item opened from another workspace while its popup is open in the first stays highlighted.
  - An early return in `open_orchestrator_popup` (Clean up busy, no workspace) never lights an item.
- **Drawer tests:** each of the three drawers still opens and closes by its selectors, at its widths. One test checks
  that the panel is the shared helper's, through a selector.
- **`tab_strip/tests/app_tabs.rs` (extended):**
  - In the App interface, `tab-accent` sits at the tab's top, inside `[left + radius, right - radius]`.
  - In the Terminal interface it sits at the bottom.
- **Gates, run one after the other in this worktree:** `just format`, `just ci`, `just lint-linux`.
- **Native QA:**
  - Open each drawer; the right-bar highlight follows it.
  - Tabs in the App and Terminal interfaces.
  - Dark ("SaaS OFA") and a light theme.

## Phases

| Id | Files | Work | Critical | Worker | Reviewer |
|---|---|---|---|---|---|
| P1.T1 | popup_style.rs, cleanup_drawer.rs, claude_drawer/render.rs, orchestrator_popup.rs, right_bar.rs (+ right_bar/tests.rs), window.rs, construct.rs, sidebar/layout_tests.rs, tab_strip.rs, tab_strip/tests/app_tabs.rs, drawer test files | everything above, one worker, one worktree | no | sonnet medium | opus medium |
