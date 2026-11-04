# Divergence-fix agent brief

Shared rules for agents fixing botfarm triage causes. The task prompt names the causes and area.

## Setup

- Worktree off origin/master: `git -C /srv/agents/work/rustframework worktree add /srv/agents/work/rf-<area> -b fix-<area> origin/master`,
  then `ln -s /srv/agents/work/rustframework/out /srv/agents/work/rf-<area>/out` (untracked). Build there.
- Commit + push branch `fix-<area>`; don't merge. Stage only your own files.
- Read CLAUDE.md, ~/.claude/CLAUDE.md, docs/net/PROBES.md (§ Triage, § Ours), docs/net/REPLAY.md
  (Regression set), docs/net/REPRO.md, and the area's docs/server/*.md.

## Loop per cause

1. Read the cause's rows in the run's `triage.md` (count, example windows, ready offline repro
   command, code location). Run the repro (~10 s, no vanilla) and read the first differing probe
   values / messages.
2. Read vanilla's code (`out/decomp/26139947/src/Assembly-CSharp/`, read only, never copy into
   tracked files; `task rsre -- xref …`). When vanilla's values aren't evident, probe them
   (docs/net/PROBES.md). Don't guess between full runs.
3. Fix ours (`/// port: Type.Method` on ported fns, `#[port]` where cheap). Re-run the repro until
   that cause is gone from the window; check other windows of the same cause.
4. A cause needing a large unported system: port the observable part only if bounded; otherwise
   write it up (what vanilla does, size) in your report instead of half-porting.

## Vanilla access

A long botfarm run is using the main install and clones farm0/farm1. If you need live vanilla,
make your own clone: `cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<area>`
and run repro against it with its own port (pick from 29100 + 20·k, k unique to your area; check
`ss -ltnu` first). One RustDedicated per clone; `repro down` when done. Check `free -g` first.

## Gate before pushing

- While iterating: `task regress -- --quick <area>` (your area + the RNG-shift canaries).
- `task regress` must pass: no ceiling exceeded. Improved entries: `regress run --update <names>`.
  A reviewed trade (a fix that pairs more actions and exposes other areas' causes): `--accept
  "<reason>" <names>` — never a blanket loosen — and put each in that commit's message as a
  trailer `Regress-Accept: <entry>: <reason>`: the merge driver keeps master's lower ceilings and
  `tools/merge-wave.sh` re-applies the trailers on the merged tree (REPLAY.md § Merging).
- Parallel agents share one ~8 GB memory scope, and each rsf-server rustc takes 1–2 GB: run every
  rsf-server/replay build, test build and clippy under `flock -o out/.build.lock <command>`, and every
  multi-entry regress/pin or any multi-window replay batch/sweep under
  `flock -o out/regress/.gate.lock <command>` (≤2 replays at once), and any vanilla server,
  truth extraction or `botfarm repro` under `flock -o out/.vanilla.lock` (~6 GB each); cargo at `-j 4`.
  The session scratchpad is tmpfs (counts as RAM): scripts only — dumps, query files and replay
  output go in your worktree's `out/`, and delete them when you report.
  Five concurrent builds swap for 1 h+; serialized, each takes minutes.
- Pin 1–3 windows where your fix removed causes (`task regress:pin`, name `<area>-<cause>`).
- `cargo test -q -j 4 --profile sim -p rsf-server -p replay` + clippy `-D warnings` on touched crates.

## Rules

Edit/Write tools for all file edits (no sed -i/perl/python/heredoc rewriting). Never `cargo fmt`.
Comments only when non-obvious. Files ≤ 300 lines. No Claude attribution in commits. Background
anything > 60 s; `-j 4`. Absolute paths, no `cd X &&` prefix.

## Report (≤ 20 lines)

Per cause: fixed / partly / not, with before→after counts on the repro windows; commits; anything
deferred with its size.
