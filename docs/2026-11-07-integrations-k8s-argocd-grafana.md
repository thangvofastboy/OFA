Status: P0–P3 implemented 2026-11-08 (P0 #31, P1 #32, P2 #33, P3 stacked on #33). Plan reviewed by the advisor in 2 rounds.
Path: full

# Kubernetes, Argo CD and Grafana in the orchestrator drawer

## Goal and scope

People who run agents in OFA also deploy what those agents build. Today
they leave the app to check a pod, an Argo CD sync or a Grafana alert.
This adds three read-mostly views to the orchestrator drawer, next to the
Databases tab, each reachable from a right-bar icon. GitHub and Linear
already exist (`orchestrator/github.rs`, `orchestrator/linear.rs`) and
are out of scope.

Each integration uses the tool or credential the user already has. OFA
stores no cluster credentials. Each one ships as its own phase and PR.

Not in scope:
- Deleting or restarting pods, scaling, or editing manifests.
- Argo CD rollback, or app create/delete.
- Grafana dashboard editing or silences.
- Clusters behind a remote OFA host: all of this is local-only, like the
  Databases tab.
- An `ofa k8s` or `ofa argocd` CLI. Agents in panes can already run
  `kubectl` and `argocd`. Wrapping them would repeat existing CLIs, which
  AGENTS.md advises against.

## Expected behaviour

### Kubernetes (`kubectl`)

- Right bar "Kubernetes" opens the drawer on the Kubernetes tab.
- Header: a context picker and a namespace picker.
  - Contexts come from `kubectl config get-contexts -o name`, and the
    picker starts on `kubectl config current-context`.
  - Namespaces come from
    `kubectl --context=… get namespaces -o jsonpath={.items[*].metadata.name}`.
  - The choice applies to OFA's own calls through `--context=…` and
    `--namespace=…`, each joined to its value in a single argument.
    OFA never runs `kubectl config use-context`, so other terminals keep
    their context.
- Body: the namespace's pods, one row each, showing name, phase or
  reason, ready count, restarts and age.
  - They are read with `kubectl get pods -o jsonpath=…`, one line per pod,
    tab-separated: name, phase, startTime, deletionTimestamp, then a list
    of container `ready` flags, `restartCount`s and waiting reasons, and
    the init containers' waiting reasons (shown as `Init:<reason>`, red).
  - Rust sums the restarts and counts the ready containers.
  - A big namespace that hits the output cap loses rows instead of
    failing to parse. With `-o json`, truncation would be a parse error.
  - Phase colours: Running and Succeeded are green, Pending is yellow,
    Failed and CrashLoopBackOff are red.
  - At most 500 rows are listed. A refresh button sits in the header.
  - The list re-reads every 10 s while the tab is shown and the app is in
    the foreground, using the same `crate::power::foreground()` gate as
    the IDE tree.
- Row actions open a new Herdr terminal tab. The tab runs one fixed
  `sh -c` line, and every value comes from the environment, exactly as
  `databases/launch.rs` does:
  - Logs: `kubectl logs -f --tail=200 --context="$OFA_K8S_CONTEXT" --namespace="$OFA_K8S_NAMESPACE" "$OFA_K8S_POD"`
  - Shell: `kubectl exec -it … -- sh -c 'command -v bash >/dev/null && exec bash || exec sh'`
  - Describe: `kubectl describe pod …`
- Failure states:
  - `kubectl` missing: "kubectl is not installed on this machine".
  - No contexts: "No kubeconfig context".
  - A `kubectl` error: its stderr, cleaned and at most 400 characters.
- Example: context `kind-dev`, namespace `default`, with pod `api-7d9`
  Running 1/1 with 0 restarts for 3h. The row reads
  `api-7d9  Running  1/1  0  3h`. Logs opens a tab titled `logs api-7d9`
  that follows its output.

### Argo CD (`argocd`)

- Right bar "Argo CD" opens the Argo CD tab.
- Apps come from `argocd app list -o json`, using the user's existing
  `argocd login` session. Each row shows name, project, sync status,
  health status, target revision, and destination namespace.
- Status colours: Synced and Healthy are green; OutOfSync and
  Progressing are yellow; Degraded, Missing and Unknown are red.
- Row actions:
  - Details and Diff open a terminal tab running `argocd app get` or
    `argocd app diff`.
  - Sync uses the Databases page's two-click pattern: a pending
    `confirm_sync: Option<String>` field (compare `confirm_file` in
    `settings_window/pages/databases.rs`). The first click turns the
    button into "Confirm sync APP to REVISION". The second click opens a
    terminal tab running `argocd app sync "$OFA_ARGO_APP"`, so the user
    sees the output. Switching the app or leaving the tab clears the
    pending confirmation.
  - Why not `menu/page.rs` `Dialog(…)`: those dialogs belong to the
    window's menu layer and act on workspaces. The drawer view is its own
    entity, and the Databases tab already set this precedent.
- When not logged in, `argocd` returns an error. The tab shows it, plus
  a hint to run `argocd login <server>` in a terminal.

### Grafana (HTTP API)

- Config: `[grafana] url = "https://grafana.example.com"`, which is also
  under Settings > Integrations.
- Token: `GRAFANA_TOKEN` in the environment first, else the system
  keyring (service `dev.herdr.gpui.grafana`), entered in Settings with
  the same keyring helper `linear_key.rs` uses.
  - The token is sent only as `Authorization: Bearer`, and only to the
    configured URL.
  - That URL must be `https://`, unless the host is `localhost` or
    `127.0.0.1`.
- Tab contents:
  1. Active alerts from Grafana's Alertmanager v2 API:
     `GET /api/alertmanager/grafana/api/v2/alerts?active=true&silenced=false&inhibited=false`.
     - The JSON is the standard Alertmanager v2 array. Fields used:
       `labels.alertname`, `annotations.summary`, `startsAt`,
       `status.state`, `generatorURL`.
     - Version floor: Grafana 9, where unified alerting became the
       default.
     - This endpoint is not in the legacy HTTP API docs index (checked
       with the Grafana docs search, 2026-11-07). P3's first task checks
       it against Grafana 11 in docker before any code. If it differs,
       the plan is updated before going on.
  2. A dashboard search box using `GET /api/search?type=dash-db&query=…&limit=50`.
     - This is documented in "Folder/Dashboard Search HTTP API". The
       fields used are `uid`, `title`, `url` and `folderTitle`.
     - Since Grafana 13 the `/api` routes are deprecated in favour of
       `/apis`, but they still work. Noted as a later migration.
  - Clicking a dashboard or alert opens its Grafana URL in an OFA browser
    tab, through the existing `Event::OpenUrl`.
- Responses are capped at 2 MB, with a 15 s timeout. ureq 3 is already a
  workspace dependency.
- Example: url `https://g.example.com`, with one firing alert
  `HighErrorRate` (summary "5xx above 2%", since 10:02). The row reads
  `HighErrorRate  firing  5xx above 2%  10:02`.

## Files touched

- `crates/ofa/src/config/right_bar.rs`: three `items!` lines, inserted
  after `databases`:
  - `kubernetes` with `icons/fan-out.svg`
  - `argocd` with `icons/git-branch.svg`
  - `grafana` with `icons/chart.svg`
- `crates/ofa/src/config/right_bar.rs` `items!` macro: it gains a
  per-item default literal, `field: Variant, icon, trk(label), default;`.
  - The existing items pass `true`. The three new ones pass `false`, so
    no user sees new icons until they enable them in Settings > General.
  - Those rows render from `RightBarItem::ALL`
    (`settings_window/pages/general.rs:537`), and the search catalog
    builds from `item.setting_id()` (`settings_window/catalog.rs:55`).
    Both pick the new items up with no extra entry.
- `crates/ofa/src/window/right_bar.rs`:
  - a `right_bar_click` arm for each item, opening the drawer through
    `show_*`
  - three `drawer_width` arms, at 0.5 each.
- `crates/ofa/src/orchestrator/view/rows.rs`: `Tab::{Kubernetes, ArgoCd, Grafana}`.
  - The drawer's tab strip (`orchestrator/view/inbox.rs:209`) and its
    keyboard cycling (`orchestrator/view.rs:898`) both walk `Tab::ALL`.
    Both skip these three tabs while their `[right_bar]` key is off.
  - The tabs stay reachable through `show_*`, so a user without kubectl
    never sees them unless they turn them on.
- `crates/ofa/src/orchestrator/view/show.rs`: `show_kubernetes`,
  `show_argocd`, `show_grafana`.
- `crates/ofa/src/orchestrator/view/event.rs`: `Event::OpenTool(tools::Launch)`.
  - `Launch` is a closed enum:
    `Kube { action: KubeAction, context, namespace, pod }` and
    `Argo { action: ArgoAction, app }`.
  - No free-form command line ever crosses the event. The window resolves
    a `Launch` to a `&'static str` `sh -c` line, a tab label and an env
    map, as `databases/launch.rs::line(kind, run)` does.
- Opening the tab: `databases/tab.rs::open_database` already
  - creates the tab (`Method::TabCreate`, with env and label) through
    `connection.request_database`,
  - keeps one `db_tab: Job` in flight, fenced by selection epoch,
    generation and boot,
  - types the job's static line once the tab exists.
  P0 extracts its body into `HerdrWindow::open_command_tab(label, env, line)`.
  `open_database` then calls it, and so does a new `open_tool` for
  `Launch`. The single in-flight job, and its `Busy` error, are shared.
  On a remote host the tool tab is refused with an `Error::Remote`-like
  message, because OFA reads clusters through this machine's
  `kubectl`/`argocd`.
- Domain modules, without GPUI:
  - `crates/ofa/src/kube.rs` and `kube/{cli.rs,parse.rs,launch.rs}`
  - `crates/ofa/src/argocd.rs`, with the same split
  - `crates/ofa/src/grafana.rs` and `grafana/{http.rs,secret.rs}`
  - Each has its own `thiserror` Error, and a root `Error` variant in
    `crates/ofa/src/error.rs`, sorted.
- Views: `crates/ofa/src/orchestrator/view/{kubernetes.rs,argocd.rs,grafana.rs}`.
- Config, Grafana only:
  - a new `crates/ofa/src/config/grafana.rs` holding the `Grafana` struct
    and its validation
  - in `Config`: a `grafana: Grafana` field, alphabetically between
    `github` and `input`, and a matching field in the raw settings struct
  - `config-gpui.example.toml`
  - `config.rs` is already at 985 of 1000 lines. If the additions cross
    the limit, P3 first moves the URL validation and defaults into
    `config/grafana.rs`, so `config.rs` holds only the field, the default
    and one assignment.
- Settings for Grafana: a new page `settings_window/pages/grafana.rs`,
  mirroring `pages/linear.rs` (95 lines): a URL field, a token field
  saved to the keyring, and a status line. It is registered where the
  Linear page is, and `persistence.rs` gains a `grafana_token` status
  like `linear_key`.
- i18n: `crates/ofa/src/i18n/vi/integrations.tsv`.
- Docs: `docs/user-guide.md`.

## Shared process runner

`databases/query.rs::capture` already holds the hard-won rules:
- no shell
- a stdin writer thread
- bounded reads
- a kill on timeout
- a 2 s drain grace once the child exits

Phase 0 depends on PR #29, which rewrote `capture` (`DRAIN_GRACE`,
`Error::Held`, `drop(writer)`). It starts only after #29 is merged into
main, from fresh main; until then, the plan steps need no code. Phase 0
extracts its process half into `crate::process::run_bounded(program, args, env, input, timeout, max_output) -> Result<Output>`.
The databases code then calls it unchanged in behaviour, and kube and
argocd use it too. No second copy of that logic.

## Risks

- **Right-bar clutter.** Every item defaults to on. Three new icons
  would appear for every user, including those without kubectl. Open
  question 1.
- **Large clusters.** `get pods -o json` across a big namespace can be
  megabytes. It is capped at 4 MB of output and 500 rows, and runs off
  the UI thread.
- **Secrets.**
  - The Grafana token is never logged, never put in argv, and never shown
    again once saved.
  - kubectl and argocd credentials stay in their own config files, and
    OFA never reads them.
- **Destructive action.** Only Argo CD Sync changes anything. It needs
  the in-app confirmation, and runs visibly in a terminal tab.
- **Platforms.** The `sh -c` lines are Unix-only. The Databases tab has
  the same limit. On Windows the actions are disabled with a message,
  but the reads work.
- **Dependency on #29.** P0 starts from main after #29 merges. P1–P3 then
  stack on P0. #30, the icon tint, touches none of these files.

## Testing

- Domain parse tests in each `tests/` dir, using fixture JSON for:
  - pods: Running, CrashLoopBackOff, Pending with a reason, completed
    jobs
  - namespaces
  - argocd apps: each sync and health value
  - grafana alerts and search
  - truncation at the row limit, and malformed JSON
- Launch-line tests: no user value appears in the line; all of them
  arrive through env. Same style as `databases/tests/launch.rs`.
- Grafana URL policy tests: https is required, the localhost exception
  holds, and the token is only for the configured origin.
- Runner tests, moved from `databases/tests/query.rs`, including the
  held-pipe test.
- View tests: headless GPUI tests in the style of
  `settings_window/pages/databases/tests.rs`:
  - the tab renders the missing-tool message
  - the rows render from an injected list
  - Sync needs confirmation
- Gates: `just ci`.
- Live, when available: kind or minikube for kubectl, a local Argo CD,
  and Grafana in docker. Mark any of these not run when they were not.

## Decisions (advisor, 2026-11-07, round 1)

1. **Right-bar defaults.** The three new icons default to off, through a
   per-item default in `items!`. No startup probe.
2. **Auto-refresh.** 10 s for pods, 30 s for Argo CD, 60 s for Grafana
   alerts. Each runs only while its tab is shown and the app is in the
   foreground.
3. **Argo CD auth.** The CLI session only. A direct API with a token is a
   later phase, if asked.

## Open questions

- None blocking. The Grafana alerts endpoint is checked live as the first
  task of P3.

## Phases

Each phase leaves `just ci` green and merges on its own, as its own PR.
Base for P0: `609608f5`, which is main with #29.

Notes carried from the advisor's second round:
- Each `Launch` enum lives in its domain module (`kube::Launch`,
  `argocd::Launch`), and is carried by `Event::OpenKube(kube::Launch)` or
  `Event::OpenArgo(argocd::Launch)`. There is no `tools` module.
- The extracted tab opener says its own "another tool tab is still
  opening" for `Busy`, not the database wording.
- The `run_bounded` held-pipe test uses `sh -c 'sleep 4 & echo hi'`. The
  sqlite3 test stays in `databases/tests/query.rs`.

Step 4: the main session does P0 itself, sequentially, and only the
reviewers the table names are spawned (decided with the advisor,
2026-11-07, under the user's rule to ask the advisor first). This gets
re-evaluated at P1.

### P0: shared runner and tab opener (refactor, no visible change)

| id | files | work | done when | difficulty | critical | maker | reviewer |
|---|---|---|---|---|---|---|---|
| P0.T1 (Base: 609608f5) | new `crates/ofa/src/process.rs`, `process/tests.rs`; `databases/query.rs`; `main.rs` (mod); `error.rs` | Move the spawn, stdin writer, bounded readers, timeout kill and drain grace out of `capture` into `process::run_bounded(program, args, env, input, timeout, max_output) -> Result<Output, process::Error>`. `Output { stdout, stderr, status, truncated }` gives `capture` what its `MAX_OUTPUT` cut and Redis exit-0 check need. `process::Error::Spawn` keeps the `io::Error`, so `capture`'s loop over `programs(kind)` can still fall back on `NotFound` (mysql to mariadb). The loop stays in `capture`. `capture` maps `TimedOut`, `Held` and `Spawn` to its own variants, so its messages stay the same. Tests first, red against the empty `run_bounded`: timeout; held pipe (`sh -c 'sleep 4 & echo hi'`, Unix); output cap; missing program keeps `NotFound`. | `cargo test -p ofa -- databases:: process::` is green; `rg -n "try_wait" crates/ofa/src/databases` prints nothing | logic, several files | yes (process) | opus/high | opus/high + advisor |
| P0.T2 | new `crates/ofa/src/tool_tab.rs`, `tool_tab/tests.rs`; `databases/tab.rs`; `databases.rs` (re-export); `window.rs` (field `db_tab` becomes `tool_tab`, kept in sorted position; the poll call at :595); `window/construct.rs`; `sidebar/layout_tests.rs`; `control/server/work.rs:61`; `main.rs` (mod); `error.rs` | Move `Job`, the fencing check, the per-frame poll that types the line, and `open_command_tab(kind, label, env, line)` into `tool_tab`, with its own `Error { Busy, NoWorkspace, Request }`. `Remote` stays in `databases::Error`: only file kinds refuse a remote host, and P1/P2 refuse it in their own callers. `kind` is a closed `tool_tab::Kind { Database }`, extended in P1 and P2, and it picks the failure flash wording. `databases/tab.rs` keeps only `start_database`, `start_saved_database` and `open_database`, as thin callers. `work.rs` reads `view.tool_tab`. The connection's `request_database` and `db_response` slot keep their names: the mailbox is unchanged, and only its owner moves. | `cargo test -p ofa -- databases:: tool_tab::` is green; `rg -n "db_tab" crates/ofa/src` prints nothing; `just ci` is green | logic, several files | yes (IPC) | opus/high | opus/high + advisor |

T1 and T2 share `main.rs` and `error.rs`, so they run in order: T1, then T2.

### P1: Kubernetes

| id | files | work | done when | difficulty | critical | maker | reviewer |
|---|---|---|---|---|---|---|---|
| P1.T1 (Base: 49464d73) | `config/right_bar.rs`, `config/tests/right_bar.rs`, `config/tests/right_bar_icons.rs`, `settings_window/controls/tests/right_bar_items.rs`, `window/orchestrator_popup/tests.rs` (only if an assertion needs it) | Add a per-item default literal to `items!` (`field: Variant, icon, trk(label), default;`), and make `Default for RightBar` use it. Every existing item passes `true`, so nothing changes yet. The `kubernetes` item itself lands in P1.T3b, together with its `right_bar_click` and `drawer_width` arms; adding it here would break those exhaustive matches. Add a test that an item declared `false` is off in `RightBar::default()`, using a test-only check of the macro output, or assert the documented defaults. | `cargo test -p ofa -- right_bar` is green; `just check-sorted` passes | pattern | no | sonnet/medium | opus/medium |
| P1.T2 | new `crates/ofa/src/kube.rs`, `kube/{cli.rs,parse.rs,launch.rs}`, `kube/tests/*.rs`; `error.rs` | Domain code, no GPUI: `contexts()`, `current_context()`, `namespaces(ctx)`, `pods(ctx, ns)` through `process::run_bounded` with `--context` and `-n`, plus `Launch { action: Logs/Shell/Describe, context, namespace, pod }` mapped to a const `sh -c` line and env (`OFA_K8S_CONTEXT`, `OFA_K8S_NAMESPACE`, `OFA_K8S_POD`). Pods use the jsonpath template below. Cap at 500 rows. | `cargo test -p ofa kube::` is green; launch tests prove no value is in the line | logic | yes (process) | opus/high | opus/high + advisor |
| P1.T3 | `orchestrator/view/rows.rs`, `show.rs`, `event.rs`, `inbox.rs`, `view.rs`, new `view/kubernetes.rs` + tests; `window/right_bar.rs`; `orchestrator/tab.rs` (event handling) | Add the tab and the `show_kubernetes` drawer. Pickers, the pod list with colours, refresh, a 10 s auto-refresh while shown and in the foreground, and a missing-kubectl message. Row actions emit `Event::OpenKube`, which the window turns into `open_command_tab` and refuses on a remote host. The strip and cycling skip the tab while `right_bar.kubernetes` is off. Add `drawer_width` and the click arm. | headless tests: missing-tool message; rows from an injected list; the strip hides the tab when off; `just ci` is green | logic, UI | no | opus/medium | opus/high |
| P1.T4 | `i18n/vi/integrations.tsv`, `docs/user-guide.md` | Translations and a docs section. | `python3 scripts/check-i18n.py` reports 0 problems | docs | no | sonnet/medium | opus/medium |

Pods jsonpath (the parser and the fixtures must agree on it):
```
{range .items[*]}{.metadata.name}{"\t"}{.status.phase}{"\t"}{.status.startTime}{"\t"}{.metadata.deletionTimestamp}{"\t"}{range .status.containerStatuses[*]}{.ready},{end}{"\t"}{range .status.containerStatuses[*]}{.restartCount},{end}{"\t"}{range .status.containerStatuses[*]}{.state.waiting.reason},{end}{"\t"}{range .status.initContainerStatuses[*]}{.state.waiting.reason},{end}{"\n"}{end}
```

Order: T1 and T2 in parallel, then T3, then T4.

Before P1 starts (advisor round 3):
- `Tab` gets a single `shown(right_bar: &RightBar) -> Vec<Tab>`, used by
  both `inbox.rs:209` and `view.rs:898`. The view learns the `right_bar`
  setting through a setter the window calls on every config load, the
  same path as `set_look`.
- `orchestrator/view.rs` is at 999 lines. P1.T3 first moves `select_tab` and its per-tab arms (view.rs:640–730) into a new `view/tabs.rs`, with no behaviour change, and only then adds the tab. The tab's match arms live in `list.rs:54/111/160`, `inbox.rs:26/197/330`, `view.rs:645/674/728/835` and `show.rs`.
- P1.T3 splits in two, run in order. T3 is the view entity
  (`view/kubernetes.rs`, rows, show, event, inbox, view.rs). T3b is the
  window side (`window/right_bar.rs` arms, `orchestrator/tab.rs`
  handling, refusing a remote host).
- `trk("Kubernetes")`, `trk("Argo CD")` and `trk("Grafana")` need vi lines,
  even identical ones, or check-i18n fails P1.T1.

### P2: Argo CD

Before P2: `argocd app list -o json` returns the full spec and status per
app, which is tens of KB each. Truncation at 4 MB would be a parse
failure, the same cliff as with kubectl. The default is `-o json` with a
16 MB cap and an explicit error, "too many apps; narrow with a project",
when the cap is hit, with a project filter field in the tab. `-o wide`
text is the fallback if the JSON proves too heavy live.

| id | files | work | done when | difficulty | critical | maker | reviewer |
|---|---|---|---|---|---|---|---|
| P2.T1 | new `crates/ofa/src/argocd.rs`, `argocd/{cli.rs,parse.rs,launch.rs}`, tests; `error.rs`; `config/right_bar.rs` (line) | `apps()` from `argocd app list -o json` through `run_bounded`, parsing name, project, sync, health, target revision and destination namespace into fixtures. `Launch { action: Get/Diff/Sync, app }` maps to a const line and `OFA_ARGO_APP`. Add the right-bar item, off by default. | `cargo test -p ofa argocd::` is green | logic | yes (process) | opus/high | opus/high + advisor |
| P2.T2 | `orchestrator/view/*` (argocd.rs new, rows, show, event, inbox, view), `window/right_bar.rs`, `orchestrator/tab.rs` | The tab: the list with colours, a 30 s refresh, the not-logged-in hint, and the two-click `confirm_sync` that clears when the app changes or the tab is left. | headless tests: Sync needs two clicks, and a refresh clears the pending sync; `just ci` is green | UI | yes (outward action) | opus/high | opus/high + advisor |
| P2.T3 | i18n, docs | Translations and docs. | i18n reports 0 problems | docs | no | sonnet/medium | opus/medium |

### P3: Grafana

| id | files | work | done when | difficulty | critical | maker | reviewer |
|---|---|---|---|---|---|---|---|
| P3.T0 | none (check only) | Start `grafana/grafana:11` in docker, make a service-account token, and check `/api/alertmanager/grafana/api/v2/alerts` and `/api/search?type=dash-db`. Record the JSON shape in the plan. The main session does this: it needs docker and curl here, and its result edits the plan. | shapes recorded in the plan | lookup | no | main session | none |
| P3.T1 | new `config/grafana.rs`; `config.rs`; example toml; `config/tests/grafana.rs` | The `[grafana] url` field. It must be https unless on localhost. Sorted in `Config`, kept under the 1000-line limit. | `cargo test -p ofa config::` is green; `just check-file-size` passes | pattern | yes (on-disk config format) | opus/high | opus/high + advisor |
| P3.T2 | new `crates/ofa/src/grafana.rs`, `grafana/{http.rs,secret.rs,parse.rs}`, tests; `error.rs` | Token from `GRAFANA_TOKEN`, else the keyring (`dev.herdr.gpui.grafana`, through the `github::Entry` helper as `linear_key.rs` uses it). ureq calls with a 15 s timeout and a 2 MB cap. The token goes only to the configured origin and is never logged. Redirects are turned off on the agent (`max_redirects(0)` in ureq 3's config), so a 3xx is an error rather than a hop to another origin. | `cargo test -p ofa grafana::` is green | logic | yes (network, secrets) | opus/high | opus/high + advisor |
| P3.T3 | `settings_window/pages/grafana.rs` (new), page registration, `persistence.rs` | A Settings page mirroring `pages/linear.rs`: the URL field, a token field saved to the keyring, and a status line. | headless settings test; `just ci` is green | pattern | yes (secrets) | opus/high | opus/high + advisor |
| P3.T4 | `orchestrator/view/grafana.rs` (new) + rows/show/event/inbox/view, `window/right_bar.rs`, `config/right_bar.rs` (line) | The tab: alerts with a 60 s refresh, the dashboard search, and clicks that open `Event::OpenUrl`. | headless tests; `just ci` is green | UI | no | opus/medium | opus/high |
| P3.T5 | i18n, docs | Translations and docs. | i18n reports 0 problems | docs | no | sonnet/medium | opus/medium |

### Status, Argo CD (2026-11-07)

- P2.T0 done (`8fe6f52d`): the list's selection moved to `view/selection.rs`; `view.rs` is at 894 lines.
- Output size, not yet measured: this machine has no Argo CD server configured (`argocd context` reports none), so `argocd app list -o json | wc -c` could not be run. The default stays JSON with a 16 MB cap, refused with "narrow it by project" when reached. Measure it on a machine with a login and record the number here before a release.
- The sync-state enum is `SyncState`, not `Sync`: clippy's `enum_variant_names` flagged `OutOfSync` under an enum named `Sync`.
- The Argo CD tab opens its tabs with `Action::{Details, Diff, Sync}`; `Sync` asks twice in the tab.
- P2.T3 (i18n and docs) done along with P2.T2.
- Project filter: later. The too-large error no longer names a filter the tab lacks.

### Status, Grafana (2026-11-08)

- P3.T0 done: Grafana 11.2 in docker. `GET /api/alertmanager/grafana/api/v2/alerts?active=true&silenced=false&inhibited=false` returns an array with `labels.alertname`, `annotations.summary`, `startsAt`, `status.state` (`active`) and `generatorURL`. `GET /api/search?type=dash-db&limit=50&query=…` returns `uid`, `title`, `url`, `type`; `folderTitle` is absent for dashboards in General. The live opt-in test `grafana::tests::http::a_real_grafana_answers_the_alert_list_and_the_search` passes against it. Version floor: both endpoints also return 200 on Grafana 9.5.0 (checked the same day), so the floor is 9.5 for these calls.
- Resolved (version floor): both endpoints return 200 on Grafana 9.5.0 and 11.2.0.
- Resolved: the Settings page edits `[grafana] url` through the same text row as the other address fields; an unsafe URL is refused on save.
- Resolved: an invalid `GRAFANA_TOKEN` shows in Settings as "set but not a valid token" while the saved token is used.
- `max_redirects(0)` is tested with a local server answering 302 to another host: the call fails with `Status(302)`.

