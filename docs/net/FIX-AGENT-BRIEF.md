# Agent brief

The rules. Playbooks and the reasons behind them: docs/WORKFLOWS.md (§ n).

## Setup
- `/srv/agents/work/rustframework/tools/worktree-add.sh --slot <your name> -b fix-<area>`: your reused worktree
  `/srv/agents/work/rf-slot-<your name>` (warm builds; the shared `out` symlink, without which locked.sh/rustc-wrap.sh
  refuse or warn), switched to a new branch from origin/master. It refuses a dirty slot or unpushed commits. Build there.
  After a branch lands, delete the branch and keep the slot.
- Never write in main's checkout (logs included); your files go in `out/<area>/`. Push `fix-<area>`; never
  merge into master; stage only your files.
- Read docs/net/REPLAY.md § Which tool and your area doc (docs/server/SERVER.md § Subsystem index).

## Loop
1. Take the top unowned row of `out/det/queue.tsv` (docs/net/replay/DET-LOOP.md; status `ready`,
   `boot`, `stepped:differs` or `stepped:unproven`). Its fn, site and scenarios are your scope. Skip
   `after-boot:ids-only` rows: boot shadows that clear when boot matches. An `ours-only` row: first
   check ours' probe hit is in the fn whose `port:` tag names the call (DET-LOOP.md § Statuses).
2. Run its `next` column: stepdiff's first differing statement names the fix (docs/oracle/STEPDIFF.md).
   `unproven` (ours skipped a `pre` field): make that field settable first. `boot`: det-phases places the
   boot-order gap; proof is the board's boot_div_id moving on. Vanilla unclear: packet (§ 1),
   `out/decomp/26139947/src/`, `task rsre -- xref`; dump or probe it (§ 4); never guess.
3. Fix at the `/// port: T.M` site (+`#[port]`). Never approximate an unported callee: port it
   (`task port:queue -- <x> --ready`, callees first) or tag its equivalent.
4. Proof: the det gate (`replay regress run <det-entry>` for the row's scenarios: no
   exact prefix shrinks); the wave does the rest. Then § Before pushing. stepdiff is a diagnostic for a
   fn-level divergence with a runnable vector; never block a push on it.
5. Prefer engine-free crates; replay is for wiring. Port a big system's bounded part, or write up its size.
- Before any temporary trace: REPLAY.md § Which tool. Never a scratch decoder.
- Fn-level divergence with a runnable vector → `task stepdiff` before reading code by hand
  (docs/oracle/STEPDIFF.md). Without one, don't wait for it.
- Find your runs with `regress mine`, not mtime. Hand-run A/Bs and on/off checks need `--fresh`.
- Master broke an entry: `tools/regress-bisect.sh` (MERGING.md § Bisect).

## Vanilla
- Own reflink clone of `/srv/agents/work/rust-builds/26139947` (never main's or farm0/1), one RustDedicated
  each, port 29100+20·k (k unique); check `ss -ltnu`, `free -g` first.
- `tools/botfarm repro up|run|down` (REPRO.md). Truth: pass the world (seed/size); stage in `out/truth-stage/<you>/`.
- Never write shared out/{truth,regress,physics,building,tap-bin,plugins} in place (§ 5). Plugin host: branch-local.
- Stop all you start (confirm the pids are gone); remove your clones.

## Locks and waiting
- `tools/locked.sh build|gate|vanilla <cmd>`; no raw flock; one hold per job. Cargo on rsf-server or replay:
  `tools/locked.sh build nice -n 10 cargo … -j 4`.
- `gate`: full regress, pins, replay batches, sweeps. `vanilla`: servers, truth, repro. A gate command whose entry
  count locked.sh can't read (not ab-bytes, det-twice, `regress run|pin`, `botfarm repro`) declares
  `LOCK_ENTRIES=<n>` or `LOCK_CLASS=full`, else it's refused.
- One heavy job at a time, logged, backgrounded past 60 s. Wait on files (§ 6); never Monitor, `tail --pid`,
  pgrep or `echo waiting`.
- Scratchpad `<scratchpad>/<area>/`: scripts only; delete only yours. Dumps go in `out/`.
- Read ≤20-line tails and ≤60-line ranges; never whole JSON/jsonl/captures.

## Iterating
- A changed rsf-server fn: `tools/fn-check.sh <T.M>` runs its vectors in seconds without building rsf-server; it says
  when an edit needs the normal build (docs/net/FN-CHECK.md). Not a proof: prepush and the gate still build.
- `cargo check -p <crate>` and named tests; no clippy or workspace tests.
  rsf-server: `cargo test --profile sim --no-default-features -p rsf-server --test server <name>`.
- Filtered regress on your target entries only: `nice -n 10`, ≤10 entries, never a full one (outside the gate
  lock it waits for the one filtered slot, `-j 1`). Quick check: `tools/prepush.sh --quick`.

## Before pushing (proof: § 2)
- No agent A/Bs (user, 2026-12-10): prepush and push; the wave judges bytes. `tools/ship.sh`, backgrounded
  (merge, prepush, merge-tree, push). Forward its last line (`SHIP …` / `SHIP-STOP <why>`) to main as your one
  message; a STOP needs your judgement. A truth install: tell main.
- `tools/ship.sh --det` when your proof is det progress: it A/Bs every det entry (`ab-bytes --base`) and commits
  its `AB-Entries:` trailer, so those moves count as declared.
- `tools/ship.sh --vector` when the change is fn-local and its fns pass their vectors: no A/B (docs/net/VECTOR-LINE.md).
- The wave lands a branch whose regress passes (no det exact prefix shrinks, no state≠ past a ceiling). Your other
  byte movers come back as `MOVED <branch>: N entries (<report>)`: read the report, then follow up or revert
  (MERGING.md § Declared entries).
- A fix confined to port fn bodies the mono-oracle proves bit-exact may carry `Oracle-Proof:`
  (MERGING.md § Oracle proofs).
- `replay regress run` the entries your fix targets (causes, not bytes). Don't copy run dirs out.
- Order-sensitive change (component insert/remove, query shape, HashMap walk, sort ties): `tools/det-twice.sh`.
- After your last `git merge origin/master`: `tools/prepush.sh` once, backgrounded. Push on PASS; re-run after
  a new commit or `merge-tree` overlap; don't chase master. A trailer- or handover-only commit re-runs in seconds:
  the cargo stage's PASS is keyed on the crates/ tools/ data/ Cargo trees (PREPUSH_FRESH=1 forces it). It fails an unmarked `.clamp(` (tools/clampcheck.py,
  before any lock) and float->int `as` (tools/floatcast.sh, in its build hold): use rsf_cast / `.mono_clamp(` or mark `as-ok:` / `clamp-ok: <why>`.
- Trailers (prepush parses them):
  - `Vector-Skip: <T.M>: <why>`: new vanilla-called port without vectors.
  - `Pin-Add: <T.M>: <why>` + a pins.toml entry per pin section read; unseedable state only.
  - `Regress-Accept: <entry>: <reason>` with `--accept`, on vanilla evidence, never blanket. Never `--update`.
  - `Regress-Retire: <entry>: replaced by <twin> (<why>)` per deleted entry; the twin toml exists; main approves.
  - A malformed one in an unpushed commit: a new commit with the corrected line plus `Trailer-Fix: <sha>: <why>`,
    which withdraws that commit's malformed lines (no rewording).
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

## Never
- pgrep -f/-x, pkill -f or killall, even read-only: use printed pids or `ps --ppid`.
- rm lock or marker files under out/, or `rm -rf …/out/…` by hand: `tools/rm-out.sh <path>` (tools/README.md § Deleting under out/).
- rebase, amend, force-push or `git stash -u` (eats the `out` symlink): merge instead.
- A new ECS component or Resource (reorders sends). Reworded `validate` lines. A relative `RSF_WORLD_TRUTH`.
- Stop for context (§ 7). A named consumer gets a direct message, never a wait (§ 8).

## Handover and report
- Handover: one file per line at `research/<line>-handover.md` (≤150 lines, path:range → fact), overwritten each push with code, deleted when the line ends.
- Report ≤20 lines to "main": per cause fixed/partly/not, before→after, shas, scores, clones left,
  deferred work + size, tools used/missing; breadth adds queue position, `TODO(exact)`, `Env`.
- A stepdiff is optional in a report, never required for a push. When quoted, it counts only if both sides
  ran and the value the fix changed is a paired step; `vanilla only` or `SKIPPED` is unproven.
