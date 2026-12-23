# Agent brief

All the rules for working here. One doc, kept short: change a rule here, don't add a second place.

## Setup
- `/srv/agents/work/rustframework/tools/worktree-add.sh --slot <name> -b fix-<area>`: your reused worktree
  `/srv/agents/work/rf-slot-<name>` on a new branch from origin/master. Work and build only there.
- Your files go in `out/<area>/`, never /tmp, main's checkout or inside a shared dir below (`out/physics/x/` is). Read ≤60-line ranges; never whole JSON or captures.
- Order of work: the task main gave you, then `task port:queue`. Read your area's doc (docs/server/SERVER.md § Subsystem index).

## Loop
1. **Vanilla first.** `task rsre -- packet 26139947 <Type.Method>` gives the callees, fields, RNG sites and our
   `file:line`. Then `out/decomp/26139947/src/`, `task rsre -- xref`. Unclear: probe or dump vanilla, never guess.
2. **Default is the translator** (`rsre emit`, research/emit/DESIGN.md): fix it or its bindings so many fns gain.
   Hand-port only what it can't express. Branches, order, constants and float widths as vanilla; math from rsf-unity.
   What you can't settle is `// TODO(exact): <what>`.
3. **Check in seconds:** `tools/fn-check.sh <T.M>` (docs/net/FN-CHECK.md), then `cargo check -p <crate>` and named tests.
4. **A fn that differs:** `task stepdiff` names the first differing statement (docs/oracle/STEPDIFF.md).
5. **A session that differs:** replay its entry; the first divergence and the `rsf_server::validate` lines name entity
   and time. Dump vanilla's state at that moment (docs/net/REPRO.md) before forming a theory (docs/net/REPLAY.md § Which tool).
6. **Native or float-heavy code:** compare with vanilla's own function offline (tools/mono-oracle, tools/unity-native)
   until 0 differ, then wire it.

## Vanilla
- Own reflink clone of `/srv/agents/work/rust-builds/26139947`, one RustDedicated each, port 29100+20·k (k unique).
  Stop what you start and remove your clones.
- Record everything a capture needs up front: rand sites, clocks, frames, probes (docs/net/TAP.md).
- Never write shared `out/{truth,regress,physics,building,tap-bin,plugins}`: stage in `out/truth-stage/<you>/`; main
  installs (docs/net/replay/MERGING.md § Installs). `regress pin` writes `<cwd>/out/regress`: run it from a private cwd.

## Locks and waiting
- `tools/locked.sh build|gate|vanilla <cmd>` around every heavy job, one hold per job (docs/net/LOCKS.md). Cargo on
  rsf-server or replay: `tools/locked.sh build nice -n 10 cargo … -j 4`.
- A gate command whose entry count can't be read declares `LOCK_ENTRIES=<n>`. Filtered replays only, ≤10 entries.
- One heavy job at a time. Over 60 s: run_in_background, chained (§ Report), then end the turn silently. No polling, no `tail -f`.

## Before pushing
- A branch that adds vectors or bench rules (`src/vector/`) first passes the shuffled run, as prepush does (state one vector
  leaves for the next): `RSF_VECTORS_SHUFFLE=1 tools/vector-check.sh out/<area>/vec`. quickcheck runs no vectors.
- `tools/prove.sh [--entries …|--reach|--full] [--capture <dir>]`, backgrounded after committing: the one A/B and pre-push check;
  master's side comes from its baseline, never a second run (FASTGATE.md § Prove). `--ship` ships when it says ready.
- `tools/ship.sh`, backgrounded: merges master, checks, pushes and queues the fast gate. `--vector` when the change is
  fn-local and its vectors pass. Never push by hand or onto a queued branch; nothing else is needed as proof.
- The gate lands a branch that is wire-exact on its sample (docs/net/replay/FASTGATE.md); the nightly runs everything.
- A change that must move no byte (perf, query reshape): `tools/ab-bytes.sh`. An order-sensitive one (component
  insert/remove, HashMap walk, sort ties): `tools/det-twice.sh`.
- Trailers, parsed by prepush: `Vector-Skip: <T.M>: <why>`, `Pin-Add: <T.M>: <why>`,
  `Regress-Accept: <entry>: <reason>` (vanilla evidence, main agrees first), `Regress-Retire: <entry>: replaced by
  <twin> (<why>)`, `Trailer-Fix: <sha>: <why>`.

## Never
- rebase, amend, force-push, reset or `git stash -u`: merge, or a new branch name.
- `pgrep -f`, `pkill`, `killall`; `rm` under out/ by hand (`tools/rm-out.sh <path>`).
- A new ECS component or Resource without asking main (it reorders sends). A pin that bends our scheduling to a
  later outcome.
- `cargo fmt`, sub-agents, edits to EXACT-PASS.md.
- A new doc, script or rule when an existing one can change. One-off scripts stay in `out/<area>/`, untracked.

## Report
- To main only, when something landed, failed for good, or needs a decision. Never "still waiting" or "nothing new".
- ≤15 lines: what changed, before → after, sha, what's left.
- Handover: `out/handover/<line>.md`, ≤100 lines, overwritten, not tracked.
- Each call and each wake-up re-reads your whole context: at most one background job alive, one chained script whose
  last line is a summary. Start it, end the turn with no message, act on the whole result when it wakes you.
- Never end a turn with "waiting…"; message main only with results.
- Cap output at the source (`tail -n`, `head`, `grep -c`, `-q`). Results go to a file; print only a summary of ≤20
  lines. Batch edits and commands.
- At ~100k tokens of context: finish the step, overwrite your handover (state, next steps, exact commands), tell main "replace me".
