---
name: premortem
description: Assume the user's project failed completely six months from now, then work backwards to the causes, so cracks are found before they are costly. Use when the user types /premortem or asks what could make a project fail before starting or committing.
---

# Premortem

Take the project in `$ARGUMENTS`, or the plan under discussion. Assume it is six months later and it has failed completely. That is a fact, not a risk.

1. Write the failure in one short paragraph, as news looking back.
2. List the causes working backwards, at least six, covering technical, people, scope, time, money, dependencies and the market or users. For each: what happened, the early sign that would have shown it, and when that sign would appear.
3. Mark the causes that are cheap to prevent now and hard to undo later: these are the cracks to fix first.
4. End with a short list: what to change in the plan, what to measure early, and the first checkpoint that would tell the user the plan is failing.

Be specific to the project. Do not soften the failure, and do not list risks nobody could act on.
