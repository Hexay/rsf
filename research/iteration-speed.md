# Iteration speed: the divergence-hunt loop

The loop: hunt (botfarm, 2 vanillas, 40 scenarios) → `botfarm triage` (`--vs` the last hunt) → 3–10
fix agents in worktrees (build, targeted replays, full regress, pins, push) → the coordinator merges
one branch at a time with a full re-verify → re-hunt.

Two passes so far: 2026-11-04 (session 6c225397 up to 11-04 15:32, 56 subagents) and 2026-11-08
(the same session from 11-04 15:32 to 11-08 00:25: 31 subagents, the hunt-10 wave). Re-run:

```sh
P=~/.claude/projects/-srv-agents-work-rustframework/6c225397-120f-4980-bd14-0b60e315c225.jsonl
python3 research/iteration-speed-mine.py $P out/iter-speed2      # per-call rows, per-step totals
python3 research/iteration-speed-regress.py out/regress          # wall per regress run (pid)
python3 research/iteration-speed-phases.py <pid>                  # load/window/post per entry of one run
python3 ~/.claude/skills/speed-up-iteration/mine-transcripts.py $P
```

## Status of the 11-04 recommendations

| # | recommendation | status (11-08) |
|---|---|---|
| 1 | memory isolation | sccache runs as its own user service (`sccache-server.service`). No build/hunt scopes, no pressure guard. No meltdown this wave: PSI 0, anon 5.9 GB of 14 GB MemoryHigh. |
| 2 | regress tomls out of the merge path, one verify per wave | Landed: `.gitattributes` merge driver (`tools/merge-regress.py`), `tools/merge-wave.sh`, `Regress-Accept` trailers. **Not used as intended**: the coordinator ran per-branch `merge-verify.sh` 21× vs merge-wave 10× since 11-04. |
| 3 | re-hunt from a capture bank | Landed: `task rebank` / `botfarm rebank`. Used 5× since. |
| 4 | tiered regress, in-process windows | `--quick <area>` + canaries landed (used 4×). In-process windows not done. |
| 5 | locked task targets, `fixgate`, wait helper | **Not landed until this pass** (`tools/locked.sh`, `tools/fixgate.sh`, below). Agents still poll: 174 `tail --pid`, 29 `until`, 41 `sleep` calls since 11-04. |
| 6 | persistent worktree slots | Not done. A fresh worktree's first replay build: 984 s wall (queue included). |
| 7 | determinism hardening | Landed (`regress --canary`, per-site RNG streams, `replay randdiff`: used 33×). |
| 8 | binary archive per merge | Landed (`botfarm archive`, `out/bin/<base>/replay`). |

## The hunt-10 wave, measured (11-05 19:49 → 11-08 00:25)

Ten fix agents. Their lives read 44–52 h, but most of that is not the loop:

| span | what | agent-hours |
|---|---|---|
| 11-05 19:49 → 21:52 | working | ~16 |
| 11-05 21:52 → 11-07 14:55 | session paused (no tool call by anyone, 2460 min) | — |
| 11-07 14:55 → 17:45 | working | ~22 |
| 11-07 17:45 → 11-08 00:23 | **gate-lock deadlock**: every agent blocked, 6.6 h | ~40 lost |

### 1. Gate-lock deadlock: 6.6 h, everything stalled

`tools/botfarm-replay.sh` took `flock -o out/regress/.gate.lock` itself, and was run under an outer
hand-written flock of the same file. flock is not re-entrant: the inner request waits forever on its
own ancestor. Every agent's next regress queued behind it.

It happened again during this pass. On 11-08 at 01:5x, rf-tapclock's
`flock -o out/regress/.gate.lock sh -c "… tools/botfarm-replay.sh …"` held the gate while its
inner flock (pid 1286924) waited on it for 19.5 min, with five requests queued behind. Killing that
one idle waiter released the gate.

### 2. Lock queueing: 25–54% of working agent time

FIFO model over the explicit `flock` calls (`locks.py`-style: wait = max(start, previous end) − start):

| span | gate wait | build wait | share of agent time |
|---|---|---|---|
| 11-05 19:49–21:52 (8 agents) | 5.9 h (p90 54 min) | 2.7 h (p90 9 min) | ~54% |
| 11-07 14:55–17:45 (8 agents) | 3.9 h (p90 29 min) | 1.75 h (p90 10 min) | ~25% |

Observed live on 11-08 00:30: six requests queued on the build lock, holders taking 5–8 min each.

### 3. Full regress: the gate's hold time, now ~4× the 11-04 figure

- 87 entries (49 on 11-04). 19 full runs since 11-05 19:45 = 10539 s of gate hold, mean 555 s.
- Per entry (runs 3215303/3203476/3210647, `iteration-speed-phases.py`): median 11.8 s =
  load 3.3 s (29%) + window 7.9 s (67%) + diff/report 0.6 s (5%). Slowest: alloweditems-workbench-s39
  28 s, combat4-climate-s38 25 s, clans-results-s33 23 s.
- Wall ≈ Σ entry time / `-j`: 1019 s / 2 = 501 s, 1084 s / 4 = 279 s. CPU-bound, scales with `-j`.
- Each replay is 0.6–1.2 GB RSS.
- The hunt-10 s29 replay hung at 95% CPU for 35 min while holding the gate. `regress run` had no
  per-entry limit at all; botfarm's own replays had 900 s.

### 4. Builds: 2–3.5 min per gate after an edit, three lock acquisitions per gate

Warm worktree, a real rsf-server edit before each step (`pub fn` appended to lib.rs), load ~60 on 16
cores:

| step | after an edit | no edit |
|---|---|---|
| `cargo build -p replay -p botfarm` | 19–101 s | 8 s |
| `cargo test --no-run -p rsf-server -p replay -p rsf-physics` | 48–71 s | 7 s |
| `cargo clippy … --all-targets` | 7–23 s | — |
| tests themselves | 14 s | 14 s |

- `touch` is not an edit: incremental reuses everything (6 s). Measure with a real item change.
- `-p replay` resolves rsf-server with no features; `-p rsf-server -p replay` (test, clippy) turns
  on `default,steam`. Every edit compiles rsf_server in two feature variants plus the test harness.
  Both are needed: regress runs the no-steam binary, tests cover steam auth.
- `cargo test` compiles rsf_server lib and its test harness at once: 2.0 + 2.4 GB RSS.
- Agents and merge-verify take the build lock once per cargo step (build, test, clippy). Each
  acquisition rejoins the queue. With N agents needing 3 serial units each, interleaved
  acquisitions finish everyone near 3N units; one acquisition per gate gives a mean finish of
  ~1.5N.
- `CARGO_INCREMENTAL=0` in agent commands is a no-op for workspace crates: `tools/rustc-wrap.sh`
  adds `-C incremental` itself.

### 5. Merges: 4–42 min each, regress-dominated

`merge-verify.sh` (coordinator scratchpad) per branch: 230–1882 s on 11-05, 1632–2544 s on 11-07.
It runs test, clippy and build as three build-lock acquisitions, then a full regress, for every
branch, after the agent already ran the same gate on its branch.

### 6. Flaky tests

`life_stats::a_saved_wound_concludes_at_its_pinned_end` failed for two agents (fixed in 0db68ea).
Its cause was a pid-named temp file shared by parallel test threads, and three more helpers had
the same bug: `tests/item_actions.rs` `pins_file`, `tests/wound_pins.rs` `pins`, `tests/pins.rs`
`load` (keyed by JSON length).

## Changes in this pass (branch fix-iterspeed)

- **`tools/locked.sh build|gate|vanilla <cmd>`**: the only way to take a shared lock.
  - Re-entrant. When an ancestor already holds the lock (found in `/proc/locks`, so a raw outer
    `flock` counts too), it runs the command directly.
  - Gotcha found on the way: on btrfs, `stat`'s device (the subvolume's) differs from the device
    `/proc/locks` prints, so holders are matched by inode plus an open fd on the lock file.
  - One blocking flock per request. A `flock -w` retry loop re-requested the lock and lost its
    place among the waiters: observed live, my request fell from 4th to 6th.
  - While waiting it prints the holder's pid, hold time and command every 5 min.
  - Used by `tools/botfarm-replay.sh`, `tools/merge-wave.sh`, `task regress` (now builds, then
    locks; safe to call under a lock) and `task rebank`.
- **Per-entry replay timeout**:
  - `regress run --timeout S` (default 600 s, ~20× the slowest entry) kills a hung replay and
    reports ERROR.
  - `tools/botfarm-replay.sh` takes `REPLAY_TIMEOUT` (default 900 s, like botfarm's).
- **`tools/fixgate.sh` / `task fixgate`**:
  - Build, test and clippy in one build-lock hold, then the full regress under the gate lock.
  - Prints one line per stage, uses pipefail, and exits non-zero on any failure.
  - Stamps a green gate of a clean tree with (tree hash, fingerprint of the out/ inputs). The same
    pair again (a fast-forward merge, a re-run) exits at once. `FORCE=1` re-runs.
  - The fingerprint skips files every run touches (sqlite `-shm`, lock files).
  - `REGRESS_J` defaults to 3 (see proof).
  - `merge-wave.sh --test` uses fixgate's cargo half (one hold, clippy included).
- **docs/net/FIX-AGENT-BRIEF.md**:
  - New § Locks: locked.sh only, the deadlock story, timeouts.
  - Gate section: fixgate, quick/named entries while iterating, the full set once.
- **Flaky tests**: one shared `tests::pins::load` with a per-call counter replaces the four copies.

## Proof: regress verdicts unchanged

Full `regress run` from the same checkout, data/regress at origin/master 761e755, 11-08 ~01:40–02:20:

| run | binary | -j | verdict | run time | max replay RSS |
|---|---|---|---|---|---|
| before | origin/master's `replay` | 2 | 87 pass, 0 fail, 0 missing/changed, 0 error | 577.5 s | 1.57 GB |
| after | fix-iterspeed's `replay` | 3 | 87 pass, 0 fail, 0 missing/changed, 0 error | 401.0 s | 1.57 GB |

- The 87 per-entry lines (differ, unmapped, kicked, probes≠, state≠, causes) are identical once
  the timing is stripped.
- Scope memory during the `-j 3` run: anon 7.2 GB of 14 GB MemoryHigh, the three replays 2.8 GB,
  memory PSI 0.
- The fixgate fingerprint of the out/ inputs was identical before and after a full run.
- The timeout path: `regress run --timeout 3 clocks-s5` → `ERROR … replay timed out after 3 s,
  killed`, no child left behind.
- Before the runs could start they queued 1450 s and ~1700 s on the gate. The second wait included
  ~20 min of a **second live deadlock** (below).

## Before → after, per step

| step | before | after |
|---|---|---|
| nested gate lock | blocks forever (6.6 h on 11-07, 20 min on 11-08 01:5x, killed by hand) | runs directly; tested nested, raw outer `flock`, across the worktree `out` symlink, on btrfs and tmpfs |
| hung replay under the gate | unbounded (hunt-10 s29: 35 min) | ≤ 600 s per regress entry, ≤ 900 s per botfarm-replay.sh window |
| full regress (87 entries) | 577.5 s at `-j 2` | 401.0 s at `-j 3` (−31%) |
| agent gate, build half | 3 build-lock acquisitions (build, test, clippy), each re-queued | 1 hold: 134 s measured (build 2 s, test 60 s, clippy 72 s, warm, after test-only edits) |
| re-gate of an identical clean tree (re-run, fast-forward merge) | full cargo + regress (~10 min + queue) | instant (stamp) |
| waiting for a lock | silent | holder pid, hold time and command every 5 min |
| flaky pins tests | 4 helpers with shared temp names (1 known flake, 2 agents hit) | 1 helper, unique file per call |

Expected per 8-branch wave, if the coordinator uses `tools/merge-wave.sh --test` (one verify) and
agents gate once with fixgate. These are estimates from the measured per-run costs, not a measured
wave:

| gate-lock work | before | after |
|---|---|---|
| agents' final full runs | 8 × 578 s = 77 min | 8 × 401 s = 53 min |
| merge verifies | 8 × 578 s = 77 min (per-branch merge-verify) | 1 × 401 s = 7 min |
| total | ~2.6 h serial | ~1.0 h |

## What's left (ranked, with numbers)

1. **Coordinator: replace per-branch `merge-verify.sh` with `tools/merge-wave.sh --test <b1 … bN>`.**
   This saves ~70 min of gate per 8-branch wave (the table above), and merges stop queueing 27–42
   min each. merge-verify's cargo half should be `tools/fixgate.sh --no-regress` (one build-lock
   hold). Its regress becomes `tools/fixgate.sh`, which also skips fast-forward merges via the
   stamp. The scratchpad script isn't in the repo, so this is the coordinator's change.
2. **Agents still run raw `flock`** until they read the new brief. The 01:5x deadlock was an agent
   running the old botfarm-replay.sh under its own flock. Merge fix-iterspeed first, and brief
   running agents to use `tools/locked.sh`.
3. **In-process regress windows** (11-04 #4): world load is 29% of each entry (3.3 s × 87 = 290 s
   CPU per run, ~95 s of wall at `-j 3`). This needs immutable shared state. Watch for bevy query
   order.
4. **`-j 4` for full runs**: 279 s measured (run 3210647) against 401 s at `-j 3`. That is +1.0–1.5 GB
   anon on top of a 2.0+2.4 GB `cargo test`, inside 14 GB MemoryHigh with ~6–7 GB anon in use. Try
   it once a pressure guard exists.
5. **Result cache keyed on (binary hash, inputs)**: an `--update`/`--accept` after a full run on
   the same binary could reuse that run's `last-<pid>/report.json` instead of replaying. Hit rate
   unknown: the transcripts don't record binary identity.
6. **Persistent worktree slots** (11-04 #6): a fresh worktree's first build was 984 s wall,
   queue included. The first test build in a fresh target was 197 s.
7. **Polling**: 174 `tail --pid` + 29 `until` + 41 `sleep` calls since 11-04. fixgate makes the
   gate one backgrounded call. A `wait-job` helper is still not written.

## Measured, not worth changing

- Triage: under 20 s. Git: 0.04 h. Decompile greps: 0.37 h over 914 calls.
- Post-window diff/report: 0.6 s per entry (5%).
- Longest-first regress scheduling: the tail is at most one entry (≤ 29 s).
- Clippy after the test build: 7–23 s.

## Still needs the user

- Nothing needs root in this pass.
- Optional: raise `user-1001.slice` MemoryMax
  (`sudo systemctl set-property user-1001.slice MemoryMax=60G`; affects every session of user agent).
  Only worth it if regress moves to `-j 4` while builds run.

## 2026-11-10 pass (hunt-13, the hunt-12/13 waves; branch speed-iter3)

Re-run (these four scripts were removed 2026-11-21; restore from git history): `iteration-speed-gate-phases.py out/gate` (fixgate queue/hold from btrfs birth times),
`iteration-speed-hunt-phases.py out/botfarm/hunt-N`, `iteration-speed-builds.py <session dir> <since>`,
`iteration-speed-merges.py <session.jsonl> <since>`. From now on every locked.sh hold appends
`name requested acquired released rc checkout cmd` to `out/.locks.log`.

| loop | measured | where the time goes |
|---|---|---|
| hunt-13 | 39 min | play 35 min (2 lanes × 20 windows × ~100 s; `--duration 90`), boot 50 s, replays hidden in the lanes, then `--vs` 147 s replays + 8 s re-judge |
| fixgate (52 full runs since 11-08) | median ~26 min | gate-lock wait 63 k s (55%), regress 37 k s (33%, median 608 s, 357–1150 s by host load), cargo 10 k s, build queue 8.5 k s |
| inner-loop builds (308 since 11-08) | median 56 s, p90 719 s | queue on the one build lock: 6 builds waiting 5–12 min at 15:30 |
| merges (29 since 11-08) | median 1175 s | per-branch merge-verify: 3 build-lock acquisitions + full regress, queued behind agents |

- 13 of 52 fixgate full runs re-gated a binary the agent had already gated (cargo ≤ 25 s, no
  compile; 9 pairs checked: every common entry's line identical). Those cost 7.4 k s of gate wait +
  7.8 k s of gate hold. Almost every fixgate failure is in another area's entries, so an
  area-only regress at fixgate would miss them: kept the full set, cut the repeats instead.
- One entry (perf, 199 Hz, dwarf): load 5.3 s of 18 s (BVH build ~12% of load, spawn
  distributions 7%, JSON 8%), the window flat (bevy queries, hash maps; rsf_physics 11% of all
  samples at opt-level 1). No single hot spot left.

Changes:
- **Regress outcome cache** (docs/net/replay/REGRESS.md § Outcome cache). Proof, same tree, -j 3: cold 807.6 s (after
  1704 s on the gate lock), then `--cached-only` 2.2 s with no lock, 130/130 pass; all 130 outcomes
  identical to master's binary run (pid 1529842). fixgate tries `--cached-only` before the gate
  lock; its stamp ignores `cache/` and lock files.
- **`botfarm --vs-bin`** + `tools/hunt.sh`: the previous binary replays each kept window inside the
  lane's slot. Proof (`speed-vs1`, 2 windows): `triage --vs` "0 to replay", 1 s; the slot time per
  window 28–48 s, under the 92 s play. Hunt: −~130 s (147 s of replays → one extra replay at the tail).
- **`tools/merge-verify.sh`** (tracked): fixgate-based (one build-lock hold, stamp, cache), re-applies
  the branch's Regress-Accept trailers (cached: no replay).
- **Lock log** `out/.locks.log` for queue measurements.

Left, ranked:
1. Hunt play (35 min): a third vanilla lane → ~24 min, but 3 × ~5 GB does not fit the 14 GB
   session scope next to replays. The user's call: `systemctl --user set-property
   agent-rustframework-<n>.scope MemoryHigh=22G MemoryMax=24G` (no root; that session only), or hunt
   with no agents running.
2. Build-lock queue: a second build slot would halve it but breaks "one heavy build per session";
   needs the same memory decision.
3. `[profile.sim.package.rsf-physics] opt-level = 3` (11% of replay samples; rebuilds rsf-server
   once): not measured, the build queue was 6 deep.
4. Coordinator: merge with `tools/merge-wave.sh --test` or `tools/merge-verify.sh`, not out/merge-verify.sh.
