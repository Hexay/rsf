# Iteration speed, 2026-11-18 (fix lines + merge waves)

Prior passes: `iteration-speed.md` (11-08/11-10), `gate-speed.md` (11-11). Data: 86 subagent
transcripts since 00:00 (107.6 agent-hours), 16 merge waves (`out/merge-wave/20261118-*`),
`out/.locks.log`; before = 11-13/11-14 (same session, same scripts).

## Headline

Replay cost per regress entry grew **2.6× alone, ~6× under the merge's `-j 6`, at one merge on
11-17 09:42** (fixed-step clock + a per-step world scan in vehicle engines), CPU-bound. It drives
both the merge wave (regress = 90% of a wave) and agents' filtered regress (the largest single
agent cost). Everything else is second order.

| | 11-13/14 | 11-18 |
|---|---|---|
| merge wave wall, median | 827 s / 722 s | **3564 s** |
| merge regress (−j 6, ~170 entries), median | 482 s / 471 s | **3220 s** |
| per-entry seconds in a merge, median / p95 | 15 / 50 | **109 / 200** |
| `attacked-fireball` in a merge | ~10 s | ~95 s |
| `attacked-fireball` alone, idle box (user CPU) | — | **47 s** (`-entry.sh`) |
| gate lock held by merge regress | 8.8 h of 24 | 13.6 h of 18.4 (74%) |
| branch merges / day | 91 (72 waves) | 62 (16 waves) |

Same entry, one binary per commit, run alone, same inputs and colliders
(`-ab.sh … "dbdd5ca0 274ef6e7 3289b34a 5fa20f75" attacked-fireball`, colliders5.bin.prev):

| binary | when | user CPU |
|---|---|---|
| dbdd5ca0 | 11-14 06:10 | 17.1 s |
| 274ef6e7 | 11-17 07:46 (before) | 17.8 s |
| 3289b34a | 11-17 09:42, merge of fix-vehicles25-pin (f82d117f, Unity fixed-step clock) | **47.1 s** |
| 5fa20f75 | now | 46.3 s |

The whole step is that one merge. Under the merge's `-j 6` the entry now takes ~2× its solo time
(95 s vs 46 s; it was 22 s vs 18 s before), so the merge regress grew ~6×, not 2.6×.

## 1. Where agent wall time goes (11-18, 86 agents, 107.6 agent-h)

`iteration-speed-2026-11-18-mine.py`. "bg" = job wall time; "idle" = the agent had ended its turn
and sat waiting for that job's notification (a subset of bg).

| job | runs | median s | p95 s | bg h | idle h |
|---|---|---|---|---|---|
| filtered regress (`replay regress run -j 2 <5–10 entries>`, often after a build) | 134 | 282 | 1153 | 16.5 | 14.2 |
| `cargo test --profile sim` (build + run) | 95 | 185 | 622 | 7.2 | 6.5 |
| plugins verify/soak (`out/plugins*/verify.sh`, 500-plugin load) | 36 | 95 | 3151 | 7.6 | 5.9 |
| vanilla captures / repro (`locked.sh vanilla`, capture.sh, map-scan) | 66 | 190 | 973 | 5.6 | 4.1 |
| world checks (`world.sh`, `trace.sh`, scenario) | 76 | 243 | 455 | 5.3 | 4.7 |
| `cargo build --profile sim` | 70 | 142 | 368 | 3.0 | 2.4 |
| multi-commit binaries (`commits.sh`, `runbin.sh`, `bins.sh`) | 11 | 516 | 4109 | 2.7 | 2.5 |
| clippy | 55 | 43 | 309 | 1.7 | 1.5 |
| soak | 9 | 328 | 2459 | 1.5 | 1.3 |

- Waiting is 54% of agent wall: 47.0 h idle on notifications + 9.4 h of foreground
  `timeout 590 tail -f … | grep -m1` polls (397 calls). 11-13 had 106 h of foreground polls
  (2611 calls) and 30.6 h of FULL fixgate (median 1935 s): both are gone.
- "Waiting for the build": cargo (build+test+clippy) is 11.8 h bg / 10.4 h idle = ~10% of agent
  wall. 175 "waiting on build/gate/lock…" phrases in 59 agents. Regress is 1.4× that.
- Agent cargo calls > 20 s: max 4 at once; ≥2 at once for 32% of build-busy time. The build lock
  queue fell from 48.4 h (11-13) to 1.7 h (merges only): agents build unlocked, under nice.
- 49 builds of a sha other than the agent's head (baselines, A/B, bisects) = 6.2 h bg.

## 2. Merge waves

`iteration-speed-2026-11-18-merges.py out 20261113 20261117 20261118`.

| phase (median s) | 11-13 | 11-17 | 11-18 |
|---|---|---|---|
| build | 82 | 126 | 118 |
| test-build | 148 | 213 | 206 |
| test | 17 | 24 | 23 |
| clippy + clippy-physx | ~25 | ~35 | ~37 |
| regress | 482 | 2611 | 3220 |
| wall | 827 | 2899 | 3564 |

Slowest entries 11-18 (median s in a wave): vehicles2-ramleave 230, vehicles-gunpairing 202,
inv3-lifestory-s14 202, hackcrate-hackprogress 201, combat-bites-s4 200, events27-halloween 200.

Failures, 11-17 + 11-18 (39 waves):

| cause | waves | cost |
|---|---|---|
| real: regress FAIL (handled by accepts/fixes) | 12 (11-18) | — |
| real: porttags lint 2, clippy 1 | 3 | ~2–7 min each |
| infra: stale plugin host (`plugin-host-before-merge` memory) | 3 | ~6 min each + redo |
| infra: rlib vanished (`extern location for rsf_physics does not exist`, batch 22 = 20261118-152350) | 1 | 6.3 min + redo; fixgate's vanish retry did not match rustdoc's wording |
| infra: timeouts under memory thrash (17 on 11-17 143021, 5 on 11-18 153317, pressure avg300 31%) | 2 | 7780 s and 3524 s waves; the timed-out entries normally take 65–155 s |

The vanish cause is still open: no other process built in the main checkout's build dir
(`/srv/agents/cache/cargo/d5/65ace992a8104f`) during batch 22; `out/.cargo-vanish.log` has 5 events
since 11-14, 3 in the main checkout.

## 3. Builds (scratch worktree, 5fa20f75, nice, −j 4)

`iteration-speed-2026-11-18-build.sh` + a body edit (early return in `farming/save.rs`).

| step | s | rebuilt |
|---|---|---|
| cold `build -p replay` (deps via sccache: 116 hits / 12 misses) | 225 | 154 units, rsf-server 148 s |
| cold `test --no-run` (fixgate's 11 packages) | 203 | 15 |
| comment-only edit: build / test-build | 7 / 8–10 | 2 |
| **body edit: build / test-build / clippy** | **45 / 94 / 27** | 2 |
| no-op build | 0.1 | 0 |

- Incremental works (tools/rustc-wrap.sh). A real edit costs ~2.5 min before any test runs, and
  the rsf-server test harness (170 k lines, opt-level 2, recompiled under cfg(test)) is 2/3 of it.
- Agents' `build` median 142 s ≫ 45 s: 39 of 83 builds over 60 s followed a git
  merge/checkout/reset in the previous 20 min (rebuilds rsf-server from scratch, 148 s).
- sccache: 92% hits (Rust 90%) lifetime; the cache sits at its 60 GiB max, so misses include evictions.
- Build dirs are already per worktree (`CARGO_BUILD_BUILD_DIR=…/{workspace-path-hash}`): 189 dirs,
  181 GB for 14 live worktrees; `/srv/agents/work` at 84%.

## 4. Ranked changes

Profile of `attacked-fireball` at 5fa20f75 (samply, 58.9 k samples, `-samply.py`):

| inclusive | function |
|---|---|
| 71.2% | `vehicle::engine::fixed_step` (via `clocks::fixed::each_step`) |
| 42.8% | `vehicle::engine::car::children` → `car::modules` |
| 33.9% | `vehicle::loot::fuel_storage` → `child_storage` |
| 21.6% | `children::parent_of` (14% self) |
| ~25% | sorts + collects of `(u64, Entity[, u32])` vecs; `str::to_lowercase` 4.7% self |

Every car/vehicle, every 1/16 s fixed step, collects **all** Networkables, sorts them, then calls
`parent_of` on each (`car::children`), once per module and again for its `EngineStorage`;
`child_storage` does the same through a fresh `world.query` and lower-cases every prefab path. Before
f82d117f (merged 11-17 09:42) a window replay "almost never" ran the fixed step, so the scan was free.

1. **Index vehicle children instead of scanning the world per step** (vehicles line, server code;
   not done here). A parent → children map (or `entity::net_cached`, keyed per frame) removes ~70% of
   this entry. Expected: entry 46 s → ~14–18 s (18 s before the clock change); the share holds on a non-vehicle entry too
   (`inv3-lifestory-s14`: fixed_step 75.8%, `parent_of` 33.7%), so merge regress 3220 s → ~800 s (771 s in the last wave
   before the change), i.e. **~−40 min per wave**, and agents' filtered regress 16.5 h → ~5 h/day. Check with `-ab.sh` before/after; outcomes must not move.
2. **Retry timed-out entries once in merge-wave** (done). 2 of 39 waves hit thrash timeouts; each
   cost a full re-run (~55 min) or a wrong attribution. Retry cost: ≤ 600 s × ⌈n/2⌉.
3. **fixgate vanish retry matches rustdoc** (done). Batch 22 class: −6 min + coordinator round-trip.
4. **Baselines from the archive** (`tools/replay-at.sh`, done). 49 builds of another sha today
   (6.2 h bg, 516 s median for multi-commit scripts); a master/merge-base baseline is an archive hit
   (~0 s) or one shared build instead of one per agent. Put it in the fix-agent brief.
5. **rsf-server test harness**: 94 s of every ~140 s edit→test-ready (body edit). Moving the 21.7 k
   lines of `src/tests/` into an integration-test crate or `rsf-server-tests` would stop the
   cfg(test) recompile of the 170 k-line lib; worth ~1 h/day of agent wait at 95 test runs. Bigger
   change; measure on one module first.

Merge `-j 6` costs 2× per entry vs alone (fireball 95 s vs 47 s) but still triples throughput:
keep it. Plugins verify (36 runs, p95 53 min) is the plugins line's acceptance run; run it once
per task, not per iteration.

## Implemented (uncommitted, worktree `/srv/agents/work/rf-speedmeas`, detached at 5fa20f75)

- `tools/fixgate.sh`: the vanish retry also matches rustdoc's `extern location for X does not exist`
  (batch 22's failure becomes one retried stage, ~2 min, not a failed wave).
- `tools/merge-wave.sh`: entries that ERROR with `timed out` are re-run once at `-j 2` after the full
  run (`regress-retry.txt`); only the retry's verdict counts. A real hang still fails after 600 s more.
- `tools/replay-at.sh <commit>`: prints `out/bin/<sha>/replay`, or the nearest first-parent ancestor's
  archive with identical binary inputs, else builds once in `../rf-bisect` under a lock and archives.
  `tools/regress-bisect.sh` now builds through it. Tested: archived hit, and a ratchet commit
  resolving to its parent's archive.

Not taken (measured): a build lock for agents (≤4 concurrent, 1.7 h of queue today vs 48 h when
everything was locked on 11-13); shared build dirs (already per worktree); a world-check cap (76 runs,
never more than ~1 at once in the wave windows sampled).

Nothing here needs root. Cleanup once the tool changes are committed: `git worktree remove --force
/srv/agents/work/rf-speedmeas` and its build dir `/srv/agents/cache/cargo/b6/cdb883383ca83c`.
Orphaned build dirs (189 dirs for 14 worktrees, 181 GB) are the larger disk item.

## Re-measure

```sh
P=~/.claude/projects/-srv-agents-work-rustframework/<session-uuid>
python3 research/iteration-speed-2026-11-18-mine.py $P 2026-11-18T00:00          # agent table
python3 research/iteration-speed-2026-11-18-merges.py out 20261113 20261118      # waves + locks
research/iteration-speed-2026-11-18-build.sh <scratch-wt> crates/rsf-server/src/farming/save.rs <dir>
research/iteration-speed-2026-11-18-ab.sh <scratch-wt> <dir> "<sha…>" attacked-fireball   # entry cost per binary
research/iteration-speed-2026-11-18-entry.sh <bin> <entry> <dir> samply && \
  python3 research/iteration-speed-2026-11-18-samply.py <dir>/<entry>.prof.json.gz 25
```
