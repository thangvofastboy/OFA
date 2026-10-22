# Orchestrator

The Orchestrator tab (`crates/ofa/src/orchestrator/`) lists a
repository's issues, pull requests, and the agent runs dispatched for them,
and dispatches new ones through the Herdr CLI. User-facing behavior is in the
crate README's "Orchestrator" section; this page is for working on it.

## Shared state with agent-launcher

The tab reads and writes agent-launcher's per-repository SQLite database, so
both applications can run against one repository at once. agent-launcher's
`docs/shared-state.md` is the contract: the file's location, the schema
version (`PRAGMA user_version`, currently 1), key formats, JSON column shapes,
and who may write what. In short:

- The database is `<data_local_dir>/agent-launcher/repositories/<uuid v5 of
  the canonical git common dir>/state.sqlite3`. Repositories on SSH hosts are
  keyed by `ssh://<destination><git common dir>` and live on this machine.
- A run's row, events, and `herdr_sessions` row are written only by its
  `runs.owner` (`agent-launcher` or `herdr-gpui`, the value this client writes). OFA never stops,
  messages, removes, or recovers agent-launcher's runs, and never takes its
  `runtime.lock`.
- Either application may replace a source's issues, but only with a complete
  listing. A capped listing, or one made while the schema is newer than this
  build knows, is shown and not written.
- A newer schema opens read-only, with a banner; nothing is downgraded.

`store.rs` implements the contract; its tests open a version-0 database as
agent-launcher wrote it and check that migration keeps its rows.

## Layout

| Module | Responsibility |
| --- | --- |
| `model.rs`, `location.rs`, `store.rs` | Records in the database's shapes, its path, and SQLite access. |
| `repo.rs` | Finding a checkout's repository, main checkout, Beads, and remote on its host. |
| `github.rs`, `gitlab.rs`, `beads.rs` | The sources: a full listing each. GitHub reads only what changed since the last sync, with a full listing again every 30 minutes; GitLab lists its open issues in full on every sync. |
| `service.rs` | The worker thread per open view: sync, reload, and the action queue. |
| `actions.rs` | Dispatch, stop, send, remove, delete: each on its own thread. |
| `prompt.rs` | Prompt profiles, agent-launcher's built-in and review prompts, and OFA's framing: a persona's role ahead, parent and blocker context after. |
| `naming.rs` | agent-launcher's branch names, and runs found from branches. |
| `view/` | The view entity: inbox, preview, item pages, dialogs. Pure row logic is in `view/rows.rs`. |
| `tab.rs` | Hosting the view in a tab: opening, restoring, the tick, and events. |
| `window.rs` | Hosting the same view in a window of its own, still fed from the main window's tick. |

The view is a GPUI entity that talks to its host only through `Event`s and
setters (`set_look`, `set_live`, `set_github`, `set_hosts`), so a tab or a
window of its own can host it. Nothing in it blocks: the worker does every disk, network, and host
script call, and the UI reads the newest `Snapshot` from a coalescing mailbox.

Live agent status comes from each connected host's Herdr snapshot, matched to
runs by host, workspace, and pane; it is never written back to the database.

Dispatch can receive `agent_pane_busy` while the new worktree's shell runs its
startup hooks. It retries only that structured rejection for up to ten seconds,
checking the terminal identity returned by worktree creation before each retry.
An accepted launch, transport failure, or agent-readiness timeout is never
replayed. Waiting happens on the action worker and observes cancellation;
permanent failures retain the normal failed-run recording and worktree cleanup.

## Board

The Board tab lays the same issues, runs and pull requests out as read-only
Kanban lanes: Backlog, Ready, Building, Attention, Review and Done. Nothing is
stored; a card's lane is derived each refresh. Done is closed or merged;
Building is a working run or an `in_progress` item; Attention is a run that
needs input or failed; Review is an idle or finished run, or a pull request
with no run; Ready carries one of the autopilot `ready_labels` (default
`ready`) with no blockers. Everything else is Backlog. The search box, filters
and sort apply to the cards as they do to the list.

## Personas and context

The dispatch dialog can put one of the bundled personas (`src/personas.rs`,
`ofa persona list`) ahead of the prompt as a "Your role" section. It
never replaces the profile or built-in prompt, whose instructions and
safeguards follow in full. For work on an issue, the dialog also adds the
item's parent issue and the issues blocking it, looked up among the synced
items of the same source; this is on by default. Their identifiers, titles,
states, and descriptions are written by whoever filed them, so each is fenced
as untrusted data and bounded (titles to 512 bytes, descriptions to 4 KiB, at
most eight blockers). Extra instructions stay last and verbatim. With no
persona and no related issues the text is exactly agent-launcher's. The
fan-out dialog offers a persona per lane in the same way.

## Branches name their item

Dispatch names a branch as agent-launcher does: `agent/<identifier>-<title>-<hash>`,
where `<hash>` is the first eight hex digits of a UUIDv5 (URL namespace) of the
item's canonical key. A read-only review uses `agent/review-<identifier>-<title>-<hash>`.
The hash makes the branch the item's own, so work is found without a database:

- a Herdr workspace on a connected host whose branch ends in an item's hash,
  working when an agent is in it and stopped when none is;
- a branch under `refs/heads/agent/` in the repository, read on each sync, that
  no workspace shows.

Each becomes a run owned by `branch`, shown like any other but never written,
and only when no recorded run already has that branch. It opens its workspace;
it has no Stop, Send, or Remove, since no application owns it.

## GitLab

`gitlab.rs` lists a GitLab project's open issues through the REST API
(`/api/v4/projects/<escaped path>/issues`), on gitlab.com or a self-managed
host, in agent-launcher's GitLab row format: `native_id` is the issue's
project `iid`. The API is reached over HTTPS, or over HTTP when the remote's
own URL is `http://`; the shared source key names only the host, so the scheme
is read from the remote each time. A token is sent only over HTTPS: over HTTP
the read is anonymous, and a project that is not public asks for an
`https://` remote. Pages follow a cursor on creation time
(`order_by=created_at`, `created_after`), which edits and closes cannot shift. Each sync is a complete listing of at most 2,000 issues, so it
may replace the cache; a larger project is shown and not written, as GitHub's
is.

Its token is looked up once per view on the worker, and again on Refresh:

1. `GITLAB_TOKEN`, then `GITLAB_ACCESS_TOKEN`, only for the host `GITLAB_HOST`
   names (gitlab.com when unset), so a gitlab.com token never reaches another
   host;
2. else `glab config get token --host <host>`, the GitLab CLI's own sign-in,
   with its environment tokens removed and the shared bounded process policy;
3. else none: public projects still list, and a private one asks for a token.

Merge requests are not listed yet. They would need `PullRequest`-like
metadata in the shared schema, which is a contract change for both
applications, and OFA has no native GitLab sign-in.

## Skills

The Skills tab lists the bundled agent skills in 18 categories, from code
quality, testing and security to design, marketing and SEO, business
operations, finance, and healthcare, so agents can serve more than code. Click
a category to open it, or type in the search box to list the skills whose
name or description matches, across every category. Each skill has a switch, and each category has one that turns all of its skills
on or off. A skill that is on is written to `~/.claude/skills` and
`~/.agents/skills`; one that is off is removed. Only files OFA wrote are ever
replaced or removed, and nothing is on until chosen, because every installed
skill puts its description into every agent's context.

The skills come from Everything Claude Code (see
`skills/library/NOTICE.md`; only each skill's `SKILL.md` is bundled, not the
scripts some of them mention). Three are written for OFA and run as slash
commands in Claude Code once on: `/redteam` attacks a plan as a critic, a rival
and a skeptic, `/premortem` assumes the project failed in six months and works
back to the causes, and `/tripwire` finds the single most fragile point and a
signal that trips early. `ofa skills` does the same from a terminal.

## Lessons and the docs outline

Agents start every run knowing nothing. Two small features carry what is
worth keeping across runs without spending many tokens.

`ofa lessons add TEXT` records one line (at most 240 characters) about the
repository the command runs in. Recording the same lesson again raises its
confidence from 50% toward 90%. Each new dispatch carries the lessons at 50%
or more, at most eight and 1,500 characters, after the issue and its context,
fenced as untrusted advice: any agent can write a lesson, so none can give
orders. `ofa lessons` lists them and `ofa lessons forget NUMBER|--all` drops
them. They are kept per repository in OFA's state folder, never in the
repository, and never sent anywhere.

When an issue is dispatched again after earlier runs on it failed (or lost
their connection), the dispatch also names how the latest three ended: the
agent and the message the run left, at most 200 characters each, fenced as
an untrusted record.

`ofa retry RUN` goes further for a run that has ended: it opens the dispatch
dialog again for the run's issue, in the orchestrator that lists it, with the
first findings of its failed quality gates (three per failed round, one line of
at most 160 characters each, kept on the run's timeline) in the extra
instructions and a branch name no other branch has. You read and edit the
dialog, and nothing is dispatched until you confirm it. A run still working is
refused.

`ofa docs outline` prints the headings of the repository's Markdown with a
rough token size for each, and `ofa docs section FILE TITLE` prints one
section, so an agent reads the table of contents first and then only what it
needs. Nothing is indexed or stored, no model is called, and paths cannot
leave the repository.

## Summarizing a run

The Agent tab's timeline has a "Summarize run" button. It sends the run's
recorded entries (what was dispatched, prompted, gated, reviewed, and how it
ended) to the company's helper, which answers in at most six lines. The helper
runs only when the company file sets `[assistant] enabled = true`, the same
switch as `ofa assist summarize`; otherwise the summary says how to turn it on.
A summary is shown only under the run it was asked for.

## Unread items

An issue or pull request is unread when it changed after you last opened it,
or appeared since you last looked. Unread rows show a dot and a bold title, the
Unread filter keeps only them, and the preview's Mark unread (or Mark read)
sets it by hand. The first time a repository is opened, what is already listed
counts as read, so the backlog does not all start unread. What you have seen is
kept per repository in OFA's state folder and never leaves the machine. It is
separate from Herdr's activity dots, which stay the daemon's.

## Linear

A repository rule in the company file, or the Linear team field of the
repository in the orchestrator's Companies tab, names a Linear team:

```toml
[repos."~/src/shop"]
linear_team = "ENG"
```

The orchestrator then lists that team's open issues (backlog, unstarted and
started states) beside the repository's own, read through Linear's GraphQL API
with the key in `LINEAR_API_KEY`. The key is read from the environment only,
never saved, and sent only to `api.linear.app` over HTTPS. Issues keep their
Linear identifiers (such as `ENG-12`), priority (urgent is P0), labels, parent,
and `blocks` relations. A missing key shows "sign in" on the source, and a
refused one asks you to replace it.

Linear issues are listed, filtered, and marked read or unread like the others.
The listing is kept in memory and read again on each sync, and is never written
to the database agent-launcher shares as a whole. The autopilot never picks a
Linear issue up.

You can start an agent on a Linear issue by hand with Dispatch. Because a run
points at an issue row, OFA first keeps that one issue, with `provider =
linear`, in the shared database; nothing else of the listing is written.
agent-launcher's contract does not name Linear, so it may show or ignore that
row. Jira issues still cannot be dispatched.

When an agent has worked on a Linear issue, "Post run result..." opens the
comment dialog with the run's outcome, branch, agent, and note filled in. It
is the same dialog as Comment: nothing reaches Linear until you press its
button, and OFA never posts a result or moves an issue on its own.

From an issue's detail panel you can change it on Linear: move it to In
progress, Done or Canceled, edit its title, description and priority (0 none,
1 urgent, 2 high, 3 medium, 4 low), comment on it, archive it, and make a new
issue in its team. Each change asks first, in a dialog or a confirmation, and
only your own click starts it; no agent or routine holds this permission.
Archiving is Linear's own, so you can restore the issue there; OFA never
deletes an issue for good. Four buttons ask your own Claude Code session about the issue, after you agree
once per run of the app that its text may be sent: "Summarize", "Find related",
"Analyze" (priority, effort, steps and risks) and "Draft comment". Claude runs
with every tool off and its answer is only shown. A drafted comment opens in the
comment dialog for you to change; nothing is posted until you send it.

## Jira

A repository rule, or the Jira project field of the repository in Settings ›
Companies, names a Jira Cloud project:

```toml
[repos."~/src/shop"]
jira_project = "ENG"
```

The orchestrator then lists that project's issues that are not done, beside
the repository's own, read through Jira's REST API v3 (`/rest/api/3/search/jql`).
The account comes from the environment only and is never saved: `JIRA_URL`
(an `https://` site address such as `https://acme.atlassian.net`, with no path
or port), `JIRA_EMAIL` and `JIRA_API_TOKEN` (an Atlassian API token). The token
is sent only to that site, over HTTPS, as Basic authentication. Issues keep
their keys (such as `ENG-12`), priority (Highest is P0), labels, parent, and
"is blocked by" links; the description is the document flattened to text. A
missing account shows "sign in" on the source, and a refused one asks you to
replace it.

Like Linear's, Jira issues are read only: listed, filtered, and marked read or
unread, never dispatched or picked up by the autopilot, and kept in memory.
Notion is not supported: a database has no fixed issue shape to read.
Jira Server and Data Center, which use another API and sign-in, are not
supported either.
