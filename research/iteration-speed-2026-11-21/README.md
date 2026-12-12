# Iteration speed, 2026-11-21 11:00–23:15 UTC

Window: 50 porting subagents (39.0 agent-h) + main (12.2 h), session 88cad981. Measured from logs only, except the
build and replay A/Bs in § Builds. Regenerate (from the main checkout root; the scripts were deleted 2026-12-10,
restore them with `git checkout 1f875a443 -- research/iteration-speed-2026-11-21`):

    python3 -I ~/.claude/skills/speed-up-iteration/mine-transcripts.py --since 2026-11-21T11:00 --until 2026-11-21T23:15 \
      --session 88cad981 --rules research/iteration-speed-2026-11-21/mine-rules.json --json out/speedup/mine3.json
    python3 -I research/iteration-speed-2026-11-21/locks.py            # lock queue vs hold per stage, per worktree
    python3 -I research/iteration-speed-2026-11-21/split.py out/speedup/mine3.json out/.locks.log
    python3 -I research/iteration-speed-2026-11-21/remote-sim.py       # remote build slots what-if

`mine-rules.json` buckets prepush / fixgate / ab-bytes / merge gate and the wait loops on them; the miner's
generic rules filed them under git/fileops.

## Where the hours went

Agent-h = each agent-second once (miner; idle on a job is charged to that job). Queue/hold = `out/.locks.log`
holds requested in the window (they overlap agent work, so they don't add up to agent-h).

| stage | agent-h | lock queue h | lock hold h | runs (rc≠0) |
|---|---:|---:|---:|---:|
| model (thinking + API) | 16.7 | – | – | – |
| prepush | 6.9 | 2.9 | 1.7 | 96 (24) |
| agent fixgate (build+test+clippy, then regress) | 4.0 | 2.5 | 5.9 | 27 + 20 (4) |
| iterate: cargo build/test/check + their wait loops | 3.7 | 2.2 | 7.2 | 164 (24) |
| ab-bytes / det-twice | 2.4 | 2.1 | 1.2 | 25 (15, mostly real DIFFs) |
| idle, waiting on a message | 1.9 | – | – | – |
| vectors / vanilla | 0.7 | 0.0 | 0.9 | 43 |
| other tools (read, grep, git, shell, Explore) | 2.7 | – | – | – |
| **agents** (incl. filtered regress, other) | **39.0** | **9.8** | **17.1** | |
| main: waiting on subagents / merge waves / AskUser / model / idle | 4.2 / 3.2 / 2.2 / 1.2 / 1.4 | 0.7 | 5.6 | 41 waves |

- Agents were blocked on a job 71% of their wall. Of the job wall, 10 h was lock queue and ~13 h compiling.
- Merge waves held the locks 5.6 h of the 12.2 h window: build+test+clippy median 317 s, regress median 189 s
  (186 entries, sum ≈ 1000 s / `-j 6`; no long tail). Agent gate waits overlapping a merge hold: 3.0 of 4.7 h;
  build waits: 3.3 of 5.1 h.
- 38 waves for 55 branch merges, 1 branch each since wave 9. Batching barely helps: pushes are sparse (sim with
  push times from the transcripts: 38 → 37 waves, ready→landed 14.3 → 13.6 min). Push → wave start is
  4.0 h summed (4.4 min per merge, main's reaction).
- The compile under every stage is one rustc: rsf-server. A merge's rebuild (wave 38, 10 rsf-server files) is
  266 s, 263 s of it rsf-server alone. Not -j bound: 266 / 261 / 245 s at `-j` 4 / 8 / 12.
- Remote slots: build 476 vs 204 s local, cargo test 450 vs 92 s, fixgate 856 vs 463 s (medians). They still pay
  off: `remote-sim.py` gives 13.4 h queue+hold as configured, 14.6 h with check/clippy-only remote, 20.3 h local-only.
- Prepush failures: 24 of 96, 16 of them clippy, usually followed by a PASS. The 6.9 h is mostly queue (median
  34 s, p90 293 s: its `bash -c` job is local-only, so it waits out every merge build) and repeated PASS runs after
  later commits.
- One serial ab-bytes over all 186 entries held the gate 1790 s and stalled merge wave 33 by ~24 min. Two other
  gate users waited 1754 s and 2891 s behind it.

## Builds

`-Z time-passes` on the wave-38 rsf-server rebuild (257 s): LLVM_thinlto 107 s, LLVM_passes 87 s, codegen_crate
88 s (these overlap), metadata 26 s, monomorphization 21 s, borrowck 13 s, typeck 13 s. About 75% is LLVM plus
local ThinLTO across the 256 codegen units incremental mode defaults to.

Wave-38 rebuild (parent → merge commit, local, `-j 4`), then a full 186-entry ab-bytes against master's binary:

| rsf-server setting | rebuild | bytes vs master | regress wall (A / B) |
|---|---:|---|---:|
| default (256 units, thin-local LTO) | 266 s | – | 169 s |
| `codegen-units = 32` | **210 s** | 0 DIFF / 186 | 168 / 167 s |
| `codegen-units = 16` | 218 s | 0 DIFF / 186 | 169 / 166 s |
| `codegen-units = 8` | 238 s | – | – |
| `codegen-units = 4` | 270 s | 0 DIFF / 186 | 169 / 165 s |
| `codegen-units = 1` | 1022 s | 0 DIFF / 186 | 168 / 165 s |
| `lto = "off"` (whole sim profile) | 127 s | 0 DIFF / 186 | 169 / **245 s** |

`lto = "off"` halves rebuilds but makes replays 45% slower: rejected, since replay wall is the gate's other half.

## Ranked cuts

| # | cut | saves (per 12 h like this one) | status |
|---|---|---|---|
| 1 | rsf-server `codegen-units = 32` in `[profile.sim.package.rsf-server]` | −56 s per rsf-server rebuild (−21%): ~2 h of build-lock hold, 35 min of merge-wave time, and the queue waits behind both | done, fix-speedup |
| 2 | `tools/ab-bytes.sh` runs each side as one `regress run -j AB_J` (default 6), not 2·N serial runs | 12 entries 112 → 27 s; 186 entries ~1800 → 352 s. ~1 h of gate hold, and no more 30-min stalls of a merge wave | done, fix-speedup |
| 3 | Merge wave: start the regress as soon as `build` is done, overlapping test-build/test/clippy/clippy-features (56–144 s, median ~75 s) | ~75 s of ~490 s per wave: ~45 min merge time, and the gate block shrinks by the same | needs a decision (same checks, more load during the overlap) |
| 4 | Agents' own full fixgate before the merge wave re-runs the same build+test+clippy+186 regress (11 jobs, median 19 min) | up to 4.0 agent-h, 5.9 h of lock hold | needs a decision (what agents must gate) |
| 5 | Prepush: run every stage after a failure and list every clippy error (one line each), not `head -n 20` of the first stage | a share of 24 reruns × (queue + 73 s hold + agent turn) ≈ 0.5–1 h | small, not done |
| 6 | Prepush's compile remote-capable (`LOCK_REMOTE_OK` like fixgate), so it stops waiting out merge builds | part of its 2.9 h queue; remote clippy/check are only 1.3× slower | not done; measure after #1 |
| 7 | Remote `cargo test` 5× slower than local (450 vs 92 s): find out why (cold remote build dirs, copy-back?) | up to 1.7 h of remote hold | open lead |

Measured, not worth changing:

- Bigger `-j` for the merge build: no gain (serial rustc).
- Batching merges: arrivals are sparse (above).
- Dropping remote slots, or check/clippy-only remote: both worse (`remote-sim.py`).
- Regress scheduling: entries 2–10 s, sum/`-j` = wall; only `-j` or per-entry cuts move it.
