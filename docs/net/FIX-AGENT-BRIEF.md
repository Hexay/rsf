# Agent brief

Rules. Playbooks and the reasons behind them: docs/WORKFLOWS.md (§ n).

## Setup
- `git -C /srv/agents/work/rustframework worktree add /srv/agents/work/rf-<area> -b fix-<area> origin/master`,
  then `ln -s /srv/agents/work/rustframework/out /srv/agents/work/rf-<area>/out`. Build there.
- Never write in main's checkout (logs included); your files go in `out/<area>/`.
- Push `fix-<area>`; never merge into master; stage only your files.
- Read docs/net/REPLAY.md (§ Which tool) and your area doc (docs/server/SERVER.md § Subsystem index).

## Loop
1. Triage rows (`out/botfarm/<run>/triage.md`) → offline repro → first divergence.
2. Read vanilla: packet first (§ 1), then `out/decomp/26139947/src/Assembly-CSharp/`, `task rsre -- xref`.
   Unclear: dump or probe vanilla (§ 4); never guess.
3. Fix with `/// port: T.M` (+`#[port]`); repro until gone; check its other windows. Fast loop:
   `regress checkpoint <entry> --at-firstdiv` → `tools/retry.sh <entry>@k` (checkpoint-pinned windows only).
4. `task port:queue -- <x> --ready`, callees first. Never approximate an unported callee: port it or tag
   its equivalent.
5. Prefer engine-free crates; replay is for wiring. Port a big system's bounded part, or write up its size.
- Before any temporary trace: REPLAY.md § Which tool. Never a scratch decoder.
- Find your runs with `regress mine`, not mtime. A/Bs and on/off checks need `--fresh`.
- `tools/replay-at.sh <sha>` gives a binary; `tools/regress-bisect.sh` finds master breaks.

## Vanilla
- Own reflink clone of `/srv/agents/work/rust-builds/26139947`; never main's or farm0/1. One RustDedicated per clone.
- Port 29100+20·k (k unique); check `ss -ltnu`, `free -g` first.
- `tools/botfarm repro up|run|down`. Truth: pass the world (seed/size); stage in `out/truth-stage/<you>/`.
- Never write shared out/{truth,regress,physics,building,tap-bin,plugins} in place; install by script (§ 5).
  Plugin host: branch-local.
- Stop all you start (confirm the pids are gone); remove your clones.

## Locks and waiting
- `tools/locked.sh build|gate|vanilla <cmd>`; no raw flock; one hold per job. Cargo on rsf-server or replay:
  `tools/locked.sh build nice -n 10 cargo … -j 4`.
- `gate`: full regress, pins, replay batches, sweeps (not a filtered regress). `vanilla`: servers, truth, repro.
- One heavy job at a time (§ 6), logged, backgrounded past 60 s. Wait on files (§ 6); never Monitor,
  `tail --pid`, pgrep or `echo waiting`.
- Scratchpad `<scratchpad>/<area>/`: scripts only; delete only yours. Dumps go in `out/`.
- Read ≤20-line tails and ≤60-line ranges; never whole JSON/jsonl/captures.

## Before pushing
- Iterate: `cargo check -p <crate>`, named tests. No clippy, `task test`/`lint` or workspace tests while iterating.
  rsf-server: `cargo test --profile sim --no-default-features -p rsf-server --test server <name>`.
- Filtered regress: `nice -n 10`, ≤10 entries, `-j 2`; never a full one.
- Proof by change class (§ 2): `tools/ab-needed.sh $(git merge-base origin/master HEAD) HEAD`.
  `skip: …` → no A/B, trailer `AB-Skip: <reason>`. Else byte A/B those entries (+1) against the merge-base
  binary from replay-at; never a stale base, the newest out/bin, a dirty tree or a private -base worktree.
- `ab-bytes.sh` judges bytes only (same|DIFF per output), not regress verdicts or causes. It keeps DIFF/ERROR
  run dirs only; don't copy them out (tools/README.md § A/B run dirs).
- After your last `git merge origin/master`: `tools/prepush.sh` once, backgrounded (the gate's cargo stage
  on the touched crates: build, tests run, clippy, porttags lint + pins; `--quick` = iterating only).
  Push on PASS; re-run after a new commit or a `merge-tree` overlap. Don't chase master after that.
- Trailers: `Vector-Skip: <T.M>: <why>` (new vanilla-called port without vectors); `Pin-Add: <T.M>: <why>`
  + a pins.toml entry per pin section read, unseedable state only; `Regress-Accept: <entry>: <reason>` with
  `--accept`, on vanilla evidence, never blanket. Never `regress run --update`.
- Vectors: a fn passing fewer vectors than the merge base's wave baseline fails the gate (REGRESS.md § Selective gate).
- Pin 1–3 cleared windows (`task regress:pin`, name `<area>-<cause>`) from a private cwd, never into shared
  out/regress (§ 5).
- Never edit a running job's scripts. Fixgate only on request.

## Breadth pass
- Goal: an empty queue, not parity; callees first, plus type entry points.
- Port faithfully (branches, order, constants, float widths; Unity math from rsf-unity); unclear →
  `// TODO(exact): <what>`, never memory.
- System code: its engine-free crate + unit tests; an unowned callee → an `Env` method.
- Core types: new rsf-server files, `pub fn` + `#[port]`, uncalled, trailer
  `Vector-Skip: <T.M>: breadth pass, unwired; capture in exact pass`.
- No wiring, fixgate, regress or vanilla. Prepush; push every 20–50 methods.

## Rules
- No pgrep -f/-x, pkill -f or killall, even read-only: use printed pids or `ps --ppid`.
- Never rm lock or marker files under out/; rm targets as `"${x:?}"`.
- No rebase, amend, force-push or `git stash -u` (eats the `out` symlink); merge instead.
- No new ECS component or Resource (reorders sends); order-sensitive changes need a wide byte A/B (§ 2).
- Keep `validate` wording stable. `RSF_WORLD_TRUTH` must be absolute.
- Don't stop for context (§ 7). Message a named consumer directly (§ 8).

## Handover and report
- Each push: update `out/<area>/handover.md` (results, run dirs, staged truth, edits in progress,
  path:range → fact) and commit it as `research/<area>-handover.md` with code, never alone.
- Report ≤20 lines to "main": per cause fixed/partly/not, before→after, shas, scores, clones left,
  deferred work + size, tools used/missing; breadth adds queue position, `TODO(exact)`, `Env`.
