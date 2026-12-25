Status: plan reviewed 2026-12-25
Path: full

# Remote control: support the system Tailscale

## Goal and scope

The desktop Remote control window (`crates/ofa/src/remote/panel.rs`) already offers a
"Tailscale" network chip that binds the listener to this machine's Tailscale address
(`remote/network.rs`, `Addresses::detect`, interfaces named `tailscale*` or carrying
`fd7a:115c:a1e0::/48`). When no address is found the chip only says "none found", dimmed.
The user cannot tell whether Tailscale is not installed, its service is not running, it is
signed out, switched off, or waiting for an admin.

Do:

- Read the local Tailscale state off the UI thread with `tailscale status --json`, as
  device discovery already does (`menu/devices/discover/tailscale.rs`).
- Under the network chips, show one Tailscale line: the state, why a phone cannot use it, and
  what to do. Offer only safe actions: open a web page, copy a command.

Already there and unchanged: the Tailscale chip fills `bind` with the interface address when
one is found. Only the status line and guidance are new. No address is taken from the status
JSON: an address on no interface (userspace networking) cannot be bound.

Do not:

- Run `tailscale up`, `login`, `systemctl` or anything needing root (user decision 2026-12-25:
  guidance only, no pkexec). The app never runs a displayed command.
- Embed Tailscale (`tsnet`), change `bind` automatically, or touch `allowed_hosts`.
- Change the phone app.
- Add an `ofa` CLI command: the app holds no new state or setting; the state is Tailscale's
  own and `tailscale status` already gives it to an agent.

Who uses it: someone pairing a phone over Tailscale from the Remote control window.

## Expected behaviour

`TailscaleState` (closed enum) from detection, and the line shown (English source text, translated
in `i18n/vi/integrations.tsv`):

| Detection | State | Line | Actions |
|---|---|---|---|
| no `tailscale` executable | `NotInstalled` | "Tailscale is not installed on this machine." | button "Download Tailscale" → `https://tailscale.com/download` |
| CLI output is not a status document (daemon unreachable) | `NotRunning` | "Tailscale is installed but its service is not running." | Linux: copyable `sudo systemctl enable --now tailscaled`; macOS/Windows: "Open the Tailscale app." |
| `BackendState` `NeedsLogin` | `SignedOut { auth_url }` | "Tailscale is signed out." | Linux: copyable `sudo tailscale up`; button "Open sign-in page" when `AuthURL` is an `https://` URL on `login.tailscale.com` |
| `NeedsMachineAuth` | `AwaitingApproval` | "This machine is waiting for approval in the Tailscale admin console." | button "Open admin console" → `https://login.tailscale.com/admin/machines` |
| `Stopped` | `Off` | "Tailscale is switched off." | Linux: copyable `sudo tailscale up`; others: "Turn it on in the Tailscale app." |
| `Starting` | `Starting` | "Tailscale is connecting…" | none (Refresh) |
| `Running` | `Running` | "Tailscale is on." (the chip shows the address) | none |
| timeout or unreadable JSON | `Unknown` | "Tailscale's status could not be read." | none |
| `NoState` or any other `BackendState` text | `Unknown` | same | none |

Examples:

- Tailscale absent: chip "Tailscale / none found" dimmed (unchanged), line below: "Tailscale is not
  installed on this machine." + "Download Tailscale".
- Status JSON `{"BackendState":"NeedsLogin","AuthURL":"https://login.tailscale.com/a/abc"}`:
  line "Tailscale is signed out." + `sudo tailscale up` with Copy + "Open sign-in page".
- `AuthURL` `http://login.tailscale.com/…`, `https://login.tailscale.com.evil.example/`, or
  `https://x@login.tailscale.com/`: no sign-in button (only the command). The URL is parsed with
  the `url` crate (workspace dependency): scheme `https`, no userinfo, no port, host exactly
  `login.tailscale.com`.
- Running, interface address `100.101.1.2`: chip as today, line "Tailscale is on.". The MagicDNS
  name is not shown: the server refuses a `Host` not in `allowed_hosts` (`remote/api.rs` host
  check), so offering the name would invite a refused connection.

The line is a pure function of (state, Tailscale address found on an interface). The CLI's
stdout is parsed first whatever its exit status, because `Stopped` and `NeedsLogin` may come with
a non-zero exit; only output that is not a status document means `NotRunning`.

| State | Address found | Line |
|---|---|---|
| `NotInstalled`, `NotRunning`, `Unknown` (probe failures) | yes | "Tailscale is on." (a missed executable on snap/nix paths or Windows, or a timeout, must not contradict the chip) |
| same | no | the row from the table above |
| `Running` | yes | "Tailscale is on." |
| `Running` | no | "Tailscale is on, but this machine has no Tailscale network interface, so a phone cannot reach OFA through it." |
| `Off`, `SignedOut`, `AwaitingApproval`, `Starting` | either | their row from the table above (a definite state always shows) |

The line is detected when the window opens and on Refresh, together with the addresses, never
while rendering. The Copy button writes only the fixed command text to the clipboard.

## Code touched

- New `crates/ofa/src/tailscale.rs` (crate root, shared): `executable()` (moved from
  `menu/devices/discover/tailscale.rs`; it also tries the name `tailscale.exe` and the location
  `C:\Program Files\Tailscale\tailscale.exe`, with no `cfg` gate: the existing `is_absolute`
  filter drops the Windows path on Unix). These extra candidates are passed only by the status
probe; discovery keeps its current candidates, so its behaviour on Windows and WSL is unchanged.
The `Status` serde type (moved, extended with
  `AuthURL`), `fn status() ->
  Result<Probe>` where `Probe` is NotInstalled / NotRunning / Status, and pure
  `TailscaleState::from_probe`. Bounded process run reuses `menu::devices::setup::run_bounded`
  (widen to `pub(crate)`) and the existing `Error::TailscaleJson` / `Error::TailscaleTimeout`.
- `menu/devices/discover/tailscale.rs`: use the shared `executable` and `Status`; behaviour unchanged.
- `remote/network.rs`: unchanged.
- `remote/panel.rs` (744 lines): hold `tailscale: Option<TailscaleState>`; detect it in
  `detect_addresses` on the background executor; render the line. No headless test opens the panel (grep of `crates/ofa/src/control` tests and
  `remote/tests` finds none), so the panel calls `tailscale::status` directly; all logic under test
  is pure. If the file would pass
  ~900 lines, put the line's rendering in new `remote/panel/tailscale_line.rs`.
- `i18n/vi/integrations.tsv`: Vietnamese for every new string.
- Docs: `docs/remote.md` (network section) and `crates/ofa/README.md` remote section.

## Risks

- Platforms: Linux verified natively; macOS CLI paths already listed in `LOCATIONS`; Windows
  lookup is new and unproven (no Windows machine). Copyable commands only on Linux.
- The status call blocks up to 5 s: it runs on the background executor only.
- `AuthURL` comes from the local daemon: untrusted; opened only after the parsed-host check.
- Moving `executable`/`Status` must not change device discovery results (existing tests in
  `menu/devices/discover/tests/sources.rs` stay green).
- No stored data or config format change.

## Testing

- Unit tests in new `crates/ofa/src/tailscale/tests.rs`: `from_probe` for every row of the table
  (fixtures use the key names confirmed on this machine: `BackendState`, `AuthURL`), the `AuthURL`
  filter cases above, Windows executable names (pure, injected `exists`).
- New `crates/ofa/src/remote/tests/tailscale_line.rs`: the whole (state × address found) matrix
  and the actions for each state (pure function, no window); stdout parsed despite a non-zero exit.
- Existing discovery tests unchanged and green.
- Gates: `just format`, `just ci`, `just lint-linux`; `just lint-windows` needs mingw (not
  installed: report NOT RUN).
- Manual QA for the user (unticked; not run by the agent, it would take the user's Tailscale
  down): Tailscale running → "Tailscale is on."; `sudo tailscale down` → "switched off";
  `sudo systemctl stop tailscaled` → "service is not running"; Refresh updates the line.

## Open questions (with defaults)

- Settings > Remote page also has a Bind field: leave it as is (default) rather than duplicate the line.
- Poll Tailscale while the window is open? Default no: open + Refresh only, like addresses.
