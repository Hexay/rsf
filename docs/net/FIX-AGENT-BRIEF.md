# Divergence-fix agent brief

Shared rules for agents fixing botfarm triage causes. The task prompt names the causes and area.

## Setup

- Worktree off origin/master: `git -C /srv/agents/work/rustframework worktree add /srv/agents/work/rf-<area> -b fix-<area> origin/master`,
  then `ln -s /srv/agents/work/rustframework/out /srv/agents/work/rf-<area>/out` (untracked). Build there.
- Commit + push branch `fix-<area>`; don't merge it yourself (§ Landing). Stage only your own files.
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

- While iterating: `task regress -- --quick <area>` (your area + the RNG-shift canaries) or the
  named entries; the full set once, at the end.
- The gate is one command, `tools/fixgate.sh` (background it): build + test + clippy + `porttags
  lint` in one build-lock hold, then under the gate lock only the regress entries whose coverage
  reaches the port fns your diff against origin/master changed, plus the RNG canaries (everything
  when you touch tools/replay, data/, Cargo.lock, another linked crate or an rsf-server file without
  port fns: REPLAY.md § Selective gate); one line per stage, exit 0 = green. New `/// port:` fns
  need `#[crate::probe::hit]` (`porttags lint --fix` adds it). The full set runs on master at merge
  (the merge queue). An entry that broke on master: `tools/regress-bisect.sh <entry> <good> <bad>`
  (REPLAY.md § Bisect). Don't take the build lock once per cargo step: each
  acquisition re-queues behind every other agent. Regress outcomes are cached per binary
  (REPLAY.md § Outcome cache): after `--accept`/`--update`/a pin, re-gating the same build
  replays only new entries, and with none skips the gate lock.
- Right before the final gate, `git merge origin/master` (other waves land meanwhile).
- The regress set must pass: no ceiling exceeded. Never `regress run --update`: only the merge
  queue ratchets, on master after the merge, so ceilings never conflict.
  A reviewed trade (a fix that pairs more actions and exposes other areas' causes): `--accept
  "<reason>" <names>` — never a blanket loosen — and put each in that commit's message as a
  trailer `Regress-Accept: <entry>: <reason>`: the merge driver keeps master's lower ceilings and
  `tools/merge-wave.sh` re-applies the trailers on the merged tree (REPLAY.md § Merging).
- Parallel agents share one memory scope, and each rsf-server rustc takes 1–2.4 GB: take the
  shared locks as § Locks says; cargo at `-j 4`, ≤6 replays at once (fixgate's `regress run -j 6`); `vanilla` has 2 slots. Five concurrent builds swap
  for 1 h+; serialized, each takes minutes. The session scratchpad is tmpfs (counts as RAM):
  scripts only, under `<scratchpad>/<area>/` — dumps, query files and replay output go in your
  worktree's `out/`. When you report, delete only those; the scratchpad itself is shared with the
  coordinator and other agents.
- Pin 1–3 windows where your fix removed causes (`task regress:pin`, name `<area>-<cause>`).

## Landing

The merge queue (a systemd service, REPLAY.md § Merge queue) merges, verifies and pushes; nobody
needs a message. After a green gate and a push:

1. `tools/merge-queue.sh add fix-<area>` (staged truth to install on landing: `--install <area>/<file>`,
   relative to `out/truth-stage/`). Pushing again later? Re-add: it replaces the queued item.
2. Wait for the result with a background Bash: `tools/merge-queue.sh wait fix-<area>` (exit 0 =
   `out/merge-queue/landed/fix-<area>`, 1 = `bounced/fix-<area>`), then end your turn.
3. Landed: done; the file names the merged sha. Bounced: read its paragraph and the wave dir it
   names (`attribution.md`, `mq-judge.tsv`, `build.txt`), fix, push, re-add.

The queue auto-accepts a failing entry your branch didn't touch only when wave attribution proves
your binary alone reproduces it (it writes the `Regress-Accept` trailer). An entry whose toml you
changed is never auto-accepted: put your reviewed accepts in trailers yourself.

## Locks

Always `tools/locked.sh build|gate|vanilla <command>`, never a raw `flock -o out/…lock`:

- `build`: every rsf-server/replay build, test build and clippy. `BUILD_SLOTS` slots (default 2;
  needs a session scope above 16 GB, else `BUILD_SLOTS=1`).
- `gate`: every multi-entry `regress run`/pin, multi-window replay batch or sweep.
- `vanilla`: any vanilla server, truth extraction or `botfarm repro` (~6 GB each).

flock is not re-entrant: a command that takes a lock its caller already holds blocks forever (the
gate deadlocked for 6.6 h on 2026-11-07 when `tools/botfarm-replay.sh`, which locks the gate itself,
ran under a hand-written `flock -o out/regress/.gate.lock`). locked.sh runs the command directly
when an ancestor holds that lock (found in `/proc/locks`, so a raw outer `flock` counts too), and
while it waits prints the holder's pid, age and command every 5 min. Waiters queue FIFO in
`out/.locks.queue/<lock>/` (merges first) and the head takes whichever slot frees first. While a
merge builds, other builds wait; during its regress they get the first build slot only, and gate
requests wait for the whole merge. `task regress`,
`task rebank`, `tools/botfarm-replay.sh` and `tools/merge-wave.sh` lock themselves: call them
bare, or under locked.sh, both are safe. Hangs can't hold the gate: `regress run` kills an entry's
replay after `--timeout S` (default 600, reported ERROR), botfarm-replay.sh after `REPLAY_TIMEOUT`
(900). A gate busy far longer than a full run (~10 min): look at the holder locked.sh names.

## Rules

Edit/Write tools for all file edits (no sed -i/perl/python/heredoc rewriting). Never `cargo fmt`.
Comments only when non-obvious. Files ≤ 300 lines. No Claude attribution in commits. Background
anything > 60 s; `-j 4`. Absolute paths, no `cd X &&` prefix. To wait: end your turn (the
background job notifies you), or run an `until …; do sleep N; done` wait as Bash with
`run_in_background` and end your turn. Not Monitor (bash-guard blocks its loops), no foreground
`tail --pid` polls, no `echo waiting` calls.

## Report (≤ 20 lines)

Per cause: fixed / partly / not, with before→after counts on the repro windows; commits; anything
deferred with its size.
