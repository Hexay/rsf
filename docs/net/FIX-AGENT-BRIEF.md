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
  A gate command other than ab-bytes/det-twice/`regress run|pin`/`botfarm repro` declares `LOCK_ENTRIES=<replays>` (≤100 queue
  ahead of fulls) or `LOCK_CLASS=full`; undeclared it's refused.
- One heavy job at a time (§ 6), logged, backgrounded past 60 s. Wait on files (§ 6); never Monitor,
  `tail --pid`, pgrep or `echo waiting`.
- Scratchpad `<scratchpad>/<area>/`: scripts only; delete only yours. Dumps go in `out/`.
- Read ≤20-line tails and ≤60-line ranges; never whole JSON/jsonl/captures.

## Before pushing
- Iterate: `cargo check -p <crate>`, named tests. No clippy, `task test`/`lint` or workspace tests while iterating.
  rsf-server: `cargo test --profile sim --no-default-features -p rsf-server --test server <name>`.
- Filtered regress: `nice -n 10`, ≤10 entries; never a full one. Outside `locked.sh gate` it waits for the one
  filtered slot and runs at `-j 1` (tools/replay/src/regress/slot.rs).
- Proof (§ 2): `tools/ab-needed.sh --tripwire 10 $(git merge-base origin/master HEAD) HEAD`; `skip: …` → no
  A/B, trailer `AB-Skip: <reason>`; else byte A/B its entries (select's picks + 10 tripwire) vs the merge-base
  binary (replay-at), never a stale base, newest out/bin, dirty tree or private -base worktree.
- Every A/B'd push carries ab-bytes' last line as a trailer: `AB-Entries: <n> selected, <m> changed: e1,…`
  (prepush fails without it or `AB-Skip`). The wave holds a branch that moves an entry it didn't list
  (MERGING.md § Declared entries), so the list must cover every entry you moved. Entries master added after
  your A/B commit that select picks fail prepush (check_unseen); run the ab-bytes line it prints, add its trailer.
- A full A/B (every entry: `ls data/regress`) instead when select says `ALL`, the branch installs truth, or
  the change is expected to move many entries; its `AB-Entries` lists all of them.
- Iterating on a behaviour fix: run only its target entries (filtered regress, or ab-bytes on ≤10). Once,
  before the push: one A/B of the set above with its control vs the merge base; a repeat on the
  same HEAD needs `FULL_AGAIN=1` and is logged (tools/README.md § ab-needed.sh).
- Full A/B's B = `tools/replay-at.sh HEAD` (commit first): it builds `RSF_LTO=thin`; an iteration (lto=off) B over
  12 entries is refused at once, before the gate queue.
- A = `out/bin/<merge-base sha>/replay` (`tools/replay-at.sh <sha>`), never a private build: only the archive hits
  the wave's A-cache. Run `tools/ab-bytes.sh` itself, never under `locked.sh gate`: it queues and pins its
  binaries at queue time (a wrapped one is refused).
- ab-bytes compares outputs, not cause lists: `replay regress run` every changed entry before pushing.
  It keeps DIFF/ERROR run dirs only; don't copy them out.
- After your last `git merge origin/master`: `tools/prepush.sh` once, backgrounded (the gate's cargo stage
  on touched crates: tests run, clippy, lint, pins, vector baseline; `--quick` = iterating). Push on PASS;
  re-run after a new commit or `merge-tree` overlap; don't chase master.
- Trailers: `Vector-Skip: <T.M>: <why>` (new vanilla-called port, no vectors); `Pin-Add: <T.M>: <why>`
  + a pins.toml entry per pin section read, unseedable state only; `Regress-Accept: <entry>: <reason>` with
  `--accept`, on vanilla evidence, never blanket. Never `--update`. `Regress-Retire: <entry>: replaced by
  <twin> (<why>)` per entry the branch deletes; twin toml must exist (main approves retirements).
- Pin 1–3 cleared windows (`task regress:pin`, `<area>-<cause>`) from a private cwd (§ 5).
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
- Never rm lock or marker files under out/. Delete under out/ only with `tools/rm-out.sh <path>` (refuses
  shared dirs; tools/README.md § Deleting under out/), never `rm -rf …/out/…` by hand.
- No rebase, amend, force-push or `git stash -u` (eats the `out` symlink); merge instead.
- No new ECS component or Resource (reorders sends); order-sensitive changes need a wide byte A/B (§ 2).
- Keep `validate` wording stable. `RSF_WORLD_TRUTH` must be absolute.
- Don't stop for context (§ 7). Message a named consumer directly (§ 8).

## Handover and report
- Each push: update `out/<area>/handover.md` (results, run dirs, staged truth, edits in progress,
  path:range → fact) and commit it as `research/<area>-handover.md` with code, never alone.
- Report ≤20 lines to "main": per cause fixed/partly/not, before→after, shas, scores, clones left,
  deferred work + size, tools used/missing; breadth adds queue position, `TODO(exact)`, `Env`.
