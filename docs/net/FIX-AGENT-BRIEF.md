# Agent brief

The rules. Playbooks and the reasons behind them: docs/WORKFLOWS.md (§ n).

## Setup
- `/srv/agents/work/rustframework/tools/worktree-add.sh /srv/agents/work/rf-<area> -b fix-<area> origin/master`
  (git worktree add + the shared `out` symlink; without it locked.sh/rustc-wrap.sh refuse or warn). Build there.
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
4. Proof: the targeted A/B plus the det gate (`replay regress run <det-entry>` for the row's scenarios: no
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
- `cargo check -p <crate>` and named tests; no clippy, `task test`/`lint` or workspace tests.
  rsf-server: `cargo test --profile sim --no-default-features -p rsf-server --test server <name>`.
- Filtered regress on your target entries only: `nice -n 10`, ≤10 entries, never a full one (outside the gate
  lock it waits for the one filtered slot, `-j 1`). Quick check: `tools/prepush.sh --quick`.

## Before pushing (proof: § 2)
- All of this in one backgrounded chain: `tools/ship.sh` (merge, A/B set, B build, A/B, trailer, prepush, push).
  Forward its last line (`SHIP …` / `SHIP-STOP <why>`) to main as your one message; a STOP needs your judgement.
- `tools/ab-needed.sh --tripwire 10 $(git merge-base origin/master HEAD) HEAD`:
  - `skip: <reason>` → no A/B; trailer `AB-Skip: <reason>`.
  - entry names (on `ALL`: its coverage picks + the 10 tripwire) → byte A/B on exactly those.
  - No agent full A/Bs: the wave measures the rest (ab-bytes refuses one). A truth install: tell main.
- Merge origin/master first, then `tools/ab-bytes.sh --base target/sim/replay <entries>`: A is the merge base's
  wave archive and its cached outputs, so nothing on A is built or replayed, except entries your branch re-pins,
  or all of them if it changes data/ (every key hashes data/). If it refuses, its line names the cause (bakes since
  the seed, or env); merge the newer master; else A = `tools/replay-at.sh <merge-base sha>`, never a branch sha,
  private build, newest out/bin or dirty tree. B = your own binary (det entries need its `-physx`: tools/det-build.sh).
- Run `tools/ab-bytes.sh` itself, never under `locked.sh gate`. One A/B per push, after iterating. No A-vs-A
  control unless a mover is unexplained.
- Commit ab-bytes' last line as the trailer `AB-Entries: <n> selected, <m> changed: e1,…`. It must list every
  entry you moved. A mover the wave finds outside it lands and comes back as `WAVE MOVED <branch>: <entries>`:
  explain or fix it forward within one wave (MERGING.md § Declared entries). prepush fails without it or `AB-Skip`, and on entries master
  added since your A/B that select picks: run the ab-bytes line it prints and commit its trailer.
- A fix confined to port fn bodies the mono-oracle proves bit-exact may carry `Oracle-Proof:` instead
  (MERGING.md § Oracle proofs).
- `replay regress run` every changed entry: ab-bytes compares outputs, not causes. Don't copy run dirs out.
- Order-sensitive change (component insert/remove, query shape, HashMap walk, sort ties): wide byte A/B +
  `tools/det-twice.sh`.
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
- Each push: update `out/<area>/handover.md` (results, run dirs, staged truth, edits in progress,
  path:range → fact; ≤150 lines, rewrite, don't append) and commit it as `research/<area>-handover.md` with
  code, never alone.
- Report ≤20 lines to "main": per cause fixed/partly/not, before→after, shas, scores, clones left,
  deferred work + size, tools used/missing; breadth adds queue position, `TODO(exact)`, `Env`.
- A stepdiff is optional in a report, never required for a push. When quoted, it counts only if both sides
  ran and the value the fix changed is a paired step; `vanilla only` or `SKIPPED` is unproven.
