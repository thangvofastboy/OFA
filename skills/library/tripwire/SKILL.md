---
name: tripwire
description: Find the single most fragile point that could make the user's whole plan fail, and a signal that trips early. Use when the user types /tripwire or asks for the one weakest link or critical assumption of a plan.
---

# Tripwire

Look at the plan in `$ARGUMENTS`, or the plan under discussion, and find the one point where, if it breaks, everything else fails.

1. Name that point in one sentence, and say why it outranks the others (what depends on it, and how little it takes to break it).
2. Name the assumption behind it, and how sure the user can be of it today (known, believed, unchecked).
3. Give a tripwire: a cheap, observable check, with a threshold and a date or milestone, that shows the point is failing before the damage spreads.
4. Give the fallback: what to do when it trips, and what to change now to make the point less fragile.

Choose one point, not a list. If two seem tied, pick the one that is harder to notice and say so.
