# Agent brief

Fast paths and reasons: docs/WORKFLOWS.md (§ n).

## Setup
- `git -C /srv/agents/work/rustframework worktree add /srv/agents/work/rf-<area> -b fix-<area> origin/master`,
  then symlink main's `out` into it. Build there.
- Never write in main's checkout (logs too); use `out/<area>/`.
- Push `fix-<area>`; never merge into master; stage only yours; `git merge origin/master` early.
- Read docs/net/REPLAY.md and your area doc (SERVER.md § Subsystem index).

## Loop
1. Triage rows (`out/botfarm/<run>/triage.md`) → offline repro → first diff.
2. Read vanilla: packet first (§ 1), `out/decomp/26139947/src/Assembly-CSharp/`, `task rsre -- xref`.
   Unclear: dump or probe vanilla (§ 4); never guess.
3. Fix with `/// port: T.M` (+`#[port]`); repro until gone; check its other windows. Fast loop:
   `regress checkpoint <entry> --at-firstdiv` → `tools/retry.sh <entry>@k`, checkpoint-pinned windows only.
4. `task port:queue -- <x> --ready`, callees first. Never approximate an unported callee: port or tag
   its equivalent.
5. Prefer engine-free crates; replay is for wiring. Port a big system's bounded part or write up its size.
- REPLAY.md § Which tool before any temporary trace; never a scratch decoder.
- Find runs via `regress mine`, not mtime; copy yours out (prunes).
- A/Bs and on/off checks need `--fresh`.
- `tools/replay-at.sh <sha>` gives a binary; `tools/regress-bisect.sh` finds master breaks.

## Vanilla
- Own reflink clone of `rust-builds/26139947`; never main or farm0/1.
- Port 29100+20·k (k unique); check `ss -ltnu`, `free -g`. One RustDedicated per clone.
- `tools/botfarm repro up|run|down`. Truth: pass the world, stage in `out/truth-stage/<you>/`.
- Never write shared out/{truth,regress,physics,building,tap-bin,plugins} in place; install by
  script (§ 5). Plugin host: branch-local.
- Stop all you start (pids gone), remove clones.

## Locks and waiting
- `tools/locked.sh build|gate|vanilla <cmd>`: no raw flock, one hold per job. Cargo building
  rsf-server or replay: `tools/locked.sh build nice -n 10 cargo … -j 4`.
- `gate`: full regress, pins, replay batches, sweeps, never a filtered regress; `vanilla`: servers,
  truth, repro.
- One heavy job at a time (build, ≤2 replays, world check or vanilla), logged, backgrounded
  past 60 s. Wait on files (§ 6); never Monitor, `tail --pid`, pgrep or `echo waiting`.
- Scratchpad `<scratchpad>/<area>/`: scripts only, delete only yours; dumps in `out/`.
- Read ≤20-line tails, ≤60-line ranges; never whole JSON/jsonl/captures.

## Before pushing
- Iterate: `cargo check -p`, named tests; no clippy, `task test`/`lint`, workspace tests.
  rsf-server: `cargo test --profile sim --no-default-features -p rsf-server --test server <name>`.
- Filtered regress: `nice -n 10`, ≤10 entries, `-j 2`, never full.
- Proof (§ 2): first `tools/ab-needed.sh $(git merge-base origin/master HEAD) HEAD`; `skip: …` → no
  A/B, trailer `AB-Skip: <reason>`; else A/B its entries vs the merge-base binary (replay-at), never a
  stale base, newest out/bin, dirty tree or private -base worktree. ab-bytes keeps only DIFF/ERROR run
  dirs; don't copy them out (tools/README.md § A/B run dirs).
- After your last merge: `tools/prepush.sh` once, backgrounded (quick; `--full` adds clippy, tests) +
  touched crates' module tests (≥1 ran). Push on PASS; re-run after a new commit or `merge-tree`
  overlap.
- Trailers: `Vector-Skip: <T.M>: <why>` (new vanilla-called port, no vectors); `Pin-Add: <T.M>: <why>`
  + a pins.toml entry per pin section read, unseedable state only; `Regress-Accept: <entry>: <reason>`
  with `--accept`, on vanilla evidence, never blanket. Never `--update`.
- Never edit a running job's scripts. Pin 1–3 cleared windows (`task regress:pin`, `<area>-<cause>`). Fixgate only on request.

## Breadth pass
- Goal: empty queue, not parity; callees first, plus type entry points.
- Port faithfully (branches, order, constants, float widths; Unity math from rsf-unity); unclear →
  `// TODO(exact): <what>`, never memory.
- System code: its engine-free crate + unit tests; unowned callee → `Env` method.
- Core types: new rsf-server files, `pub fn` + `#[port]`, uncalled, trailer
  `Vector-Skip: <T.M>: breadth pass, unwired; capture in exact pass`.
- No wiring, fixgate, regress or vanilla. Prepush; push every 20–50 methods.

## Rules
- No pgrep -f/-x, pkill -f, killall, even read-only: printed pids or `ps --ppid`.
- Never rm lock or marker files under out/; rm targets as `"${x:?}"`.
- No rebase, amend, force-push or `git stash -u` (eats `out`); merge.
- No new ECS component or Resource (reorders sends); byte A/B wide.
- Stable `validate` wording (cause key). `RSF_WORLD_TRUTH` must be absolute.
- Don't stop for context (§ 7). Message a named consumer directly (§ 8).

## Handover, report
- Each push: update `out/<area>/handover.md` (results, run dirs, staged truth, edits in progress,
  path:range → fact); commit it with code, never alone.
- Report ≤20 lines to "main": per cause fixed/partly/not, before→after, shas, scores,
  clones left, deferred work + size, tools used/missing; breadth adds queue position, `TODO(exact)`, `Env`.
