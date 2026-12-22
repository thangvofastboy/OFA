# Android header usage bar: stale numbers, flat look, quick profile switch

Path: full (Rust + three Android files).

## Problem

"thanh usage trên mobile không chạy, bỏ viền xung quanh đi, bỏ màu nền để trùng
với màu nền header đi, thêm tính năng chạm vào sẽ đổi nhanh profile".

## Root cause of "không chạy"

The header shows the current claude-swap profile's 5h/7d from the computer's
`profiles` overview field. The computer builds it in
`claude_swap::usage::from_state`, which takes the first `.usage-cache.json`
entry whose key starts with `name|`. claude-swap keeps one entry per
`name|email`, so a profile that was ever logged in to another account has two;
the first in file order is often the old one. On this machine 8 of 15 profiles
resolve to an entry hundreds of hours old (for example `test4`: 91/65 from
34 days ago instead of 0/42 from 1.5 h ago). After switching to such a profile
the bar shows weeks-old numbers that never change. The recommended ("best")
profile is picked from the same stale numbers.

Not reproduced for the profile current today (`thangvo`): its fresh entry is
first in file order (`preserve_order` is on through gpui), and claude-swap
refreshes it about every 5 minutes. So this is a confirmed bug that matches
the symptom after a switch, not a proven cause of what the user saw.

Second, deliberate behaviour (kept): under 400 dp the pill shows only on the
terminal and chat tabs.

## Changes

1. `crates/ofa/src/claude_swap/usage.rs`: among `name|` entries take the one
   claude-swap touched last, by `at` (read) or `checked` (failed check), so a
   fresh error note is not hidden behind another account's old numbers. Test in
   a new topic file `claude_swap/tests/newest_entry.rs`, both key orders.
2. `Chrome.kt`: drop the pill's background and border (keep the clip for the
   ripple); a tap opens a `SaasMenu` of the computer's profiles
   (`sortProfilesForDisplay`, current checked, disabled greyed). Picking one
   calls the caller's `switchProfile`.
3. `Home.kt`: pass `profiles` and a switch that runs at once, without the
   confirm dialog (lead's decision: menu then pick is two deliberate taps). One
   local `switchProfileTo` (`api.switchProfile` and the optimistic `current`
   update) serves both this and the Overview card's dialog, under `guarded`.
4. Pure row logic `profilePicks` with a JUnit topic file.

## Verification

`./gradlew testDebugUnitTest -q`, `./gradlew lintDebug -q`, the focused cargo
test. Not run: `just ci`, lint-linux/windows, on-device check.
