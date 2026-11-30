# Native QA: Clean up drawer (feat/cleanup-more-groups)

Build under test: `dist/OFA-20261129.1-x86_64-unknown-linux-gnu.AppImage`.

This branch has been verified headless only. `just ci` and `just lint-linux` passed on c241f09d; `just lint-windows` did
not run because mingw is missing.

Tick each box only after doing the step on the real desktop. A step that needs root changes your system; the
"Safe to skip" column says when you can leave it for a spare machine or VM.

## Before you start

- [ ] Start the AppImage, open the Clean up drawer from the right bar, and let the scan finish.
- [ ] Note the free space the drawer shows for `/` and home.

## Groups and ticks

- [ ] Dev tool caches, App caches, Trash and old temp files, IDE caches and System appear in that order, each with a
      size.
- [ ] Trash, `/tmp` entries, Maven and unknown `~/.cache` folders start unticked; ticking the group header does not
      tick them.
- [ ] With `cargo build` (or `npm install`) running in a pane, rescan: that tool's cache starts unticked.
- [ ] With VS Code or a JetBrains IDE open, rescan: its cache starts unticked.
- [ ] A `tmux` session running: no `tmux-*` folder is offered under temp files.
- [ ] Root groups carry a lock and say how many password prompts follow.

## User-group removal

- [ ] Tick one dev cache (e.g. pip) and Clean: it goes, and the report shows its size under the right colour.
- [ ] Bind mount: `mkdir -p ~/.cache/qa-bind ~/qa-keep && touch ~/qa-keep/keep && sudo mount --bind ~/qa-keep
      ~/.cache/qa-bind`. The `qa-bind` entry must not be removable, and `~/qa-keep/keep` must survive any clean.
      Undo with `sudo umount ~/.cache/qa-bind`.

## Root groups (pkexec)

| Step | Check | Safe to skip |
|---|---|---|
| Tick apt cache, Clean | one polkit prompt; after it the apt cache is empty | no |
| Tick apt cache, cancel the polkit prompt | the row says "Not authorized"; nothing else changed | no |
| Leave a polkit prompt open more than 10 minutes | the run ends with "Not authorized" and the drawer can be closed | yes |
| Tick an old kernel package and Clean | it is removed, `dpkg --audit` prints nothing, the running kernel (`uname -r`) is never listed | yes, on a VM |
| Quit OFA while dpkg runs (Ctrl+Q right after authorizing) | `dpkg --audit` prints nothing afterwards | yes, on a VM |
| Tick two root groups, close the drawer between the two prompts | the second command never prompts | no |
| Tick a disabled snap revision and Clean | it is removed; an active revision is never listed | no |
| Tick the journal and Clean | journal usage drops to about 200 MB | no |
| While a root command runs, open the orchestrator popup | a flash says Clean up is running a command; the drawer stays | no |

## Report and look

- [ ] After a run, the report shows free space before and after for each disk, a coloured bar per group that grows
      in once, the skipped items with reasons, and sizes marked "up to", "≥" or "≈" where they are estimates.
- [ ] While a run goes, only the running row pulses, next to the command it runs.
- [ ] Light theme and dark theme: every colour and swatch is readable.
- [ ] A narrow window (about 600 px): the drawer and its rows do not clip.
