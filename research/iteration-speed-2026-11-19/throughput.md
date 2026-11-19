# Porting throughput and the remaining surface (2026-11-19)

origin/master @ 1969bca1, build 26139947. Scripts (`tp-*.py`) are beside this file. Inputs: out/ledger,
out/census (the 2026-11-11 session), out/decomp/26139947/index.json, out/packets, and the coordinator
session's subagent transcripts. A tag is one distinct `/// port:` name; 4066 tags resolve to 4148 methods.

## 1. Throughput

Sources: `tp-history.py` (each day's last first-parent commit) and `tp-agents.py` (active h = transcript time
with gaps ≤ 10 min). Kind columns count non-merge commits by the paths they touch (`classify()`).

| day | tags | crates kLOC | vectors | regress | port | fix | pin | ratchet | tooling | docs | Regress-Accept | active h |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 11-03 | 1525 | 207.8 | 0 | 25 | 18 | 16 | 3 | 6 | 18 | 7 | 0 | 20.7 |
| 11-04 | 1695 | 214.6 | 0 | 59 | 20 | 6 | 3 | 17 | 17 | 7 | 6 | 38.5 |
| 11-05 | 1713 | 216.6 | 0 | 78 | 10 | 2 | 1 | 8 | 3 | 0 | 31 | 18.5 |
| 11-07 | 1738 | 217.7 | 0 | 87 | 5 | 1 | 1 | 1 | 2 | 0 | 5 | 3.0 |
| 11-08 | 1837 | 222.4 | 0 | 116 | 21 | 22 | 3 | 39 | 2 | 3 | 119 | 39.5 |
| 11-10 | 1867 | 224.5 | 0 | 146 | 8 | 21 | 4 | 30 | 10 | 6 | 55 | 36.9 |
| 11-11 | 2424 | 259.0 | 225 | 156 | 39 | 28 | 3 | 43 | 25 | 14 | 52 | 62.2 |
| 11-12 | 2809 | 282.8 | 342 | 165 | 53 | 41 | 2 | 19 | 14 | 37 | 32 | 59.6 |
| 11-13 | 3511 | 322.6 | 673 | 166 | 52 | 71 | 5 | 19 | 8 | 69 | 5 | 117.2 |
| 11-14 | 3594 | 327.7 | 673 | 166 | 14 | 17 | 3 | 7 | 1 | 12 | 4 | 32.4 |
| 11-17 | 3813 | 340.9 | 673 | 169 | 37 | 47 | 3 | 8 | 2 | 48 | 9 | 68.9 |
| 11-18 | 4068 | 356.8 | 673 | 170 | 44 | 61 | 14 | 19 | 10 | 57 | 48 | 95.3 |
| 11-19 | 4188 | 362.9 | 673 | 181 | 8 | 19 | 8 | 12 | 17 | 32 | 21 | 31.0 |

The "pin" column undercounts pin work (240 of 1383 subjects mention "pin"). Idle: 11-06, 11-09, 11-15, 11-16.

| period | Δ tags | Δ kLOC | active agent-h | output Mtok | tags / active h | tags / Mtok |
|---|---|---|---|---|---|---|
| P1 11-04..10: divergence hunts | 342 | 16.7 | 136.4 | 28.3 | **2.5** | 12 |
| P2 11-11..13: porting plan (packets, vectors) | 1644 | 98.1 | 239.0 | 54.8 | **6.9** | 30 |
| P3 11-14..19: fix and merge waves | 677 | 40.3 | 227.6 | 47.1 | **3.0** | 14 |

- **P2 was 2.8× faster than P1, then the rate fell back.** P2's tags went largely into the engine-free crates,
  which went from under 45 tags each to 89–305. After 11-13 they nearly stopped: rsf-deploy +1, rsf-vehicle +4,
  rsf-npc 0, rsf-farm 0, rsf-io +132. `data/vectors` has stayed at 673 files since 11-13.
- **Overhead commits.** Since 11-02: 228 regress ratchets and 387 `Regress-Accept` trailers. 248 subjects say
  "handover", 142 of them in P3 (28% of P3's commits).
- **Agent churn.** Since 11-11 there have been 212 serially numbered area agents (`agents-list.py 2026-11-11`):
  npc 49, plugins 35, events 32, vehicles 30, gatherfarm 28, io 27; 372 transcripts over 466.6 active h (~1.25 h each). The plan said one agent per system for its whole life (research/porting-plan.md:97).
- **Waiting and verification dominate, not typing.** Foreground tool hours over 552 transcripts (scratchpad `stats/summary.md`): wait/poll 124.3, regress 64.5, gate 58.6, replay 23.8, cargo 14.0; vectors 2.7, rsre 1.4, Edit 0.5.

## 2. Remaining surface

Source: `tp-surface.py`. Called = vanilla ran the method in the 64-min census. C# lines = 0.132 per IL byte,
calibrated on 23.5k lines of sampled bodies. ConsoleGen, a 270 KB convar table, is excluded.

| Assembly-CSharp, non-generated | methods | IL KB | est. C# kLOC |
|---|---|---|---|
| all | 38816 | 3247 | 428 |
| ported (tag resolves) | 4148 | 624 | 82 |
| called / called + ported / called + pinned | 8471 / 2197 / 541 | 870 / 381 / 51 | 115 / 50 / 6.7 |
| **called + unported, IL > 12** | **4269** | **428** | **56.5** |
| never called, unported, IL > 12 | 19166 | 2075 | 274 |

| area (by type name) | called | % ported | unported, non-trivial | est. C# kLOC | biggest unported types |
|---|---|---|---|---|---|
| other | 1926 | 15 | 1168 | 18.2 | LegsAnimator, AntiHack, Buoyancy, GamePhysics |
| ai/npc | 1670 | 20 | 625 | 6.6 | LivestockAnimal, RustNavMeshAgent, SenseComponent |
| vehicles | 1034 | 27 | 523 | 6.0 | RidableHorse, BaseVehicle, BoatAI, CargoShip |
| world/spawn/terrain | 722 | 20 | 447 | 5.7 | WaterLevel, WeatherPreset, Weather |
| net/core | 782 | 39 | 383 | 5.7 | Analytics, BaseNetworkable, ServerMgr |
| player | 687 | 32 | 363 | 5.6 | BasePlayer (246), ClanManager, PlayerInventory |
| items, building, io, events, combat | 1650 | 30–40 | 760 | 8.7 | ItemContainer, Door, IOEntity, DeepSeaManager |

- **Not server logic:** ~242 of these (43.5 KB IL, 10%): FIMSpace LegsAnimator/IK, Analytics, PerformanceLogging, EACServer.
- **ETA.** The remainder is ~4570 methods, ~57k C# lines (called + unported, plus pinned, minus the above). At
  P3's rate that is ~1500 active agent-h; at P3's 38 active h per calendar day, **~40 days** (P2's rate: ~17).
  Neither figure includes exactness (only 10% of tags are checked per function, §4) or the 19k never-called methods.
- **The denominator is shaky.** 1951 of the 4148 ported methods (47%) never ran in the census (e.g. the brain
  ports: brains are pinned). 447 of 4513 tags (10%) do not resolve (262 no method, 91 bad hint, 94 ambiguous);
  `ledger` exits 1 on these (tools/rsre/README.md:113), but no merge gate uses it.

## 3. Pins

Source: `tp-pins.py`. Ceilings are compared on the same 78 regress entries at every date.

| date | regress entries | ceilings: differ / state_diffs / unequal_probes | `rsf.pins` sections | pin code lines |
|---|---|---|---|---|
| 11-05 | 78 | 6185 / 27598 / 86413 | 26 | 3384 |
| 11-10 | 146 | 4117 / 20153 / 43765 | 26 | – |
| 11-13 | 166 | 3920 / 19370 / 38136 | 27 | – |
| 11-19 | 181 | 3602 / 17997 / 37476 | 29 | 5340 |

- **Pins are growing, not shrinking.** SpawnPins (crates/rsf-server/src/gather/pins.rs:92) went from 26 to 29
  sections. Pin-named code (`*pins.rs`, `puppet*`, `*_ticks.rs`) grew 58% while crates/ grew 68%; the new pin
  code since 11-05 is events +291 lines, vehicle +215, autoturret +166, metabolism +82. Commit subjects that
  mention "pin": P1 32% (108/341), P2 9% (48/542), P3 17% (84/500).
- **New ports barely move the end-to-end score.** Ceilings fell mostly in P1. From 11-10 to 11-19 the differ
  ceiling fell only 12.5% while tags grew 2.2×.
- **Pinned methods are undercounted.** data/systems.toml:102-123 maps only 5 of the 29 sections to methods.
  Pinned areas also carry unwired ports: brains are pinned while rsf-ai has 107 tags and rsf-npc 112, and
  SpawnGroup fill is pinned while spawn_group has 114 tags.

## 4. Verification mix

Source: `tp-verify.py`. Each tag counts once. **vector** = a `data/vectors/**/<T.M>.jsonl` exists and the crate
implements `rsf_vectors::check::Port`; **probe only** = `#[hit]`/`#[port]`, seen only by replays and regress.

| area | tags | vector | probe only | neither |
|---|---|---|---|---|
| rsf-io | 386 | 196 | 0 | 190 |
| rsf-deploy, rsf-vehicle, rsf-farm, rsf-npc | 557 | 244 | 0 | 313 |
| rsf-ai | 107 | 0 | 0 | 107 |
| rsf-server | 3348 | **0** | 3142 | 206 |
| other crates (antihack, physics, nav, …) | 115 | 0 | 6 | 109 |
| **total** | 4513 | **440 (10%)** | 3148 (70%) | 925 (20%) |

- **Vectors exist only in the five engine-free crates** (`Port` impls: rsf-io/src/vector/mod.rs:33, rsf-deploy:31,
  rsf-farm:26, rsf-npc:48, rsf-vehicle:106). **No rsf-server module has one**, including deployable (371 tags),
  vehicle (343), events (291), entity (253), combat (148), clans (127). Antihack has its own trace oracle.
- **The harness is the cost; probe config is cheap.** vector/ code is 41% of rsf-deploy (3606 of 8795 lines),
  39% of rsf-npc and 15% of rsf-io. The probe config is 743 `[[probe]]` entries in 46 tomls.

## 5. Strategy options

**a. C#→Rust translator: low value.** Source: `tp-pairs.py`, 381 random ports against their decompiled bodies.
- Rust/C# lines: median 0.67 (p25 0.42, p75 1.00). Control flow maps 1:1 in all 6 pairs read: combat/drop_container.rs:113, spawn_group/spawn.rs:112,
  rsf-deploy/src/ovens/state.rs:55, events/bradley/scientists.rs:212, events/heli/zones.rs:135,
  deployable/electric/cctv.rs:98.
- **State access does not map.** Each module has its own field view (`fields()` in base/bag.rs:45,
  door_model.rs:38, lock.rs:33), the engine crates take `dyn Env`, and ports fold in pin and Load gotchas
  (cctv.rs:98) and silent specialisations (zones.rs:135 swaps a helper call for a constant).
- **Syntax is the easy part.** 80% of the 3833 remaining called bodies found (64% of their IL) use no physics,
  NavMesh, transform, coroutine or LINQ, but there is no uniform ECS API to emit against. Edit takes 0.5 h of
  2372 agent-h, and mechanically derived bodies come close to "never copy out/decomp into tracked files".
  If anything, generate skeletons only: signature, tag, the packet's callee list, TODOs.

**b. Generated vector probes: cheap, but gated by the harness.** `rsre packet` already lists per-method Reads,
Writes, Rng and Convars, which map to a probe's `state`, `statics` and `rng` (a generator is ~0.5 d). It pays off
only once rsf-server ports run under `check::run_dir` (rsf-vectors/src/check.rs:32, :265): proposal 1.

**c. Callee-first ordering: yes.** `tp-deps.py` ran `rsre xref callees` on 60 of the 690 tags added since 11-13.
Of their Assembly-CSharp callees, 36% (120/329) are ported, 25% non-trivial unported, 4% pinned. **34 of the 60
(57%)** call at least one non-trivial unported method, which gets inlined, approximated or skipped.

| # | proposal | cost | expected gain |
|---|---|---|---|
| 1 | **rsf-server vector harness.** Build a World from a vector's `pre` via persist/'s save/Load path: one generic `Port` for rsf-server, fed by (b)'s generated probes | 3–5 d | Per-function checks for the 70% of tags that are end-to-end only, instead of the 247 h spent on wait, gate and regress (vectors: 2.7 h so far) |
| 2 | **Callee-first queue per system** from `rsre packet`: leaves first, trivial getters batched | 0.5 d | Up to 57% fewer ports on unported callees; each port can be checked as it lands |
| 3 | **Return to P2's mode:** whole systems into the engine-free crates, under vectors | process | 6.9 vs 3.0 tags per active hour (2.3×); those crates froze when P2 ended |
| 4 | **Pins as a ratchet.** Map all 29 sections in `[[pin]]`; a merge fails if the pinned-method count rises | 0.5 d | Pins grew 58% unmeasured; un-pinning becomes visible |
| 5 | **Fix the denominator.** Longer census with every scenario pack, exclude non-server types, gate merges on 0 unresolved tags | 0.5 d + run | Narrows the 19k never-called methods behind the ETA error bar; removes 447 dead tags |
| 6 | **Fewer handovers:** one agent per area per day, wrapping at the token cap | process | 212 agents and 142 handover commits since 11-11, each re-reading its area |
| 7 | **Park the unwired brain ports** (rsf-ai 107, rsf-npc 112; pinned, never run) until a world check exists. Budget plugins (35 agents) apart from porting | process | About 15% of area agents freed for called, unported work |
| 8 | **Skeleton-only translator** (a) | 1–2 d | Small: typing is not the bottleneck |

Gotcha: rsre targets net9, this box has only .NET 10: `DOTNET_ROLL_FORWARD=Major dotnet tools/rsre/bin/Release/net9.0/rsre.dll …`.
