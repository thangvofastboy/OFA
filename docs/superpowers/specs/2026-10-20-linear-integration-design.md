# Linear integration: design

Date: 2026-10-20
Status: approved in chat for the summary; awaiting builder check.

## Intent

The orchestrator already lists Linear issues read-only (`LINEAR_API_KEY`,
`crates/ofa/src/orchestrator/linear.rs`) and can start an agent on any listed
item. The user wants to work with Linear from OFA: find issues, change their
status, create issues, and use AI on them, without opening a browser.

## Goals

- Search issues in a team and see their state.
- Change an issue's status and create an issue.
- Find issues similar to or related to one another in the same team.
- Send an issue's content to an agent, using the orchestrator's existing
  dispatch path.

## Non-goals

- No new top-level page or tab. Linear actions live in the orchestrator view.
- No automatic writes. Nothing changes on Linear without a confirmation.
- No editing of descriptions, labels, assignees, or priorities in this round.
- No OAuth flow. The key is pasted once.

## Anti-goals

- A key must never be written to a config file, a log, or the database
  shared with agent-launcher.
- A write must never happen because an AI suggested it.

## Decisions (approved)

1. **API key.** Entered in Settings and stored in the operating system's
   keyring, as the GitHub sign-in stores its token. `LINEAR_API_KEY` is still
   read when set, so existing setups keep working.
2. **Features.** Basic: search, change status, create issue. AI: find related
   or duplicate issues in the team, and dispatch an issue to an agent.
3. **Placement.** Inside the existing orchestrator view: a search field and
   action buttons on Linear rows and in their detail panel.
4. **Confirmation.** Every write to Linear (status change, create, comment,
   assign) asks first.
5. **AI model.** The Claude Code session already on the machine, run
   non-interactively (`claude -p`). The output is free text, so OFA parses
   it and must treat a parse failure as "no answer", not as an instruction.

## Constraints

- Linear's GraphQL API is the only transport. Requests are bounded (size,
  time, page count) as the existing reader already is.
- The UI thread never waits on the network or on `claude`. Work runs on a
  background worker and results apply through the existing orchestrator
  channel.
- Errors use typed variants in a new `linear` error enum, as the crate already
  does. Messages shown to the user never include the key.

## Left to the builder (our call, marked)

- **Our call:** the search uses Linear's `searchIssues` or a filtered
  `issues` query, whichever the API version supports for the team.
- **Our call:** "related" means the same labels or a title similarity score
  computed locally first; `claude -p` only ranks the shortlist.
- **Our call:** `claude -p` runs with no tools and a fixed prompt, and its
  output must be JSON matching a schema, so parsing stays strict.
- **Our call:** status changes list the team's workflow states from Linear
  and never assume state names.

## More calls from the builder check (ours, marked)

- **Our call, scope of writes:** this round writes only two things: change an
  issue's status and create an issue. Comment and assign are not built; the
  confirmation rule in decision 4 applies to them when they are added later.
  Results of "find related" are display-only: the user can open an issue or
  dispatch it to an agent, never write to Linear from an AI result.
- **Our call, search:** each search calls Linear's API (a new bounded worker
  query), not the in-memory listing, so it can include closed issues. "Find
  related" also includes closed issues, since duplicates are often closed.
- **Our call, team:** the team is the one already configured for the
  repository (`linear_team`). Create issue, workflow states and search all use
  it. Choosing another team is out of scope.
- **Our call, create form:** title is required, description is optional.
  Priority and labels are not set at creation in this round.
- **Our call, keyring:** if the OS keyring is unavailable, saving the key is
  refused with a typed error that names `LINEAR_API_KEY` as the fallback; the
  key is never written to a file. When both a keyring key and `LINEAR_API_KEY`
  exist, the environment variable wins, as `GH_TOKEN` does for GitHub.
- **Our call, `claude` missing:** the AI buttons stay visible but disabled,
  with a tooltip saying `claude` was not found or is not signed in.

## Privacy of issue content (decided)

Sending an issue's title and description to the Claude Code session (an
external AI service) asks the user once per OFA session, then remembers the
answer until the app quits. The user's "ok" was read as accepting this
recommendation; the user may change it.

## Open questions for the user

None. The design is ready for the plan.
