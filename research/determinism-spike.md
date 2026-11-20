# T4 spike: deterministic vanilla (2026-11-11)

Plan item: research/porting-plan.md § T4. Build 26139947, Linux install clone
`rust-builds/26139947-determinism`, port 29280. Mode: tap mod `RSF_DETERMINISM=<seed>`
(`tools/tap/src/DetMode.cs` and neighbours), runner `tools/determinism-run.sh`.

**Verdict (stage 2).** Idle vanilla is reproducible: three 600 s runs on the small map draw
the same 990,700-record Random stream and end in bit-identical saves (1034 / 1034 entities,
deep-sea PhysX convoy included). With one scripted bot, a recorded input stream replayed at its
recorded frames gives the same: three 75 s replays identical in draws and saves. The stage-1
parting was boot order, not invokes: load-order state that survived into the start frame
(§ Stage 2). Time warp keeps timer outcomes, not per-frame integrations. Stage-1 text below is
kept for its numbers; § Stage 2 supersedes its open items.

## What the mode does

| Lever | How | Count |
|---|---|---|
| Frame step | `Time.captureDeltaTime = dt` (default 1/32 s); `fixedDeltaTime` stays 1/16 (FixedUpdate every 2nd frame) | — |
| Boot | `Time.timeScale = 0` from mod load to the server-start frame, so `Time.time` = 0.0 at start in every run (before: 1600–1700 s, boot frame count 30k–108k varies with disk) | — |
| Wall-clock reads | callers transpiled (Unity's getters are InternalCalls): `realtimeSinceStartup[AsDouble]`, `unscaledTime[AsDouble]`, `TimeEx.realtimeSinceStartup/currentTimestamp`, `DateTime.Now/UtcNow`, `Environment.TickCount`, `Stopwatch.GetTimestamp/Elapsed*`, `RealTimeSince/Until` operators (Mono inlines their IL past a patched body). Realtime = 3600 s frozen through boot, then 3600 + frame × dt; Stopwatch elapsed = 0 inside a frame | 514 methods, 765 call sites, 2.2–3.1 s at boot |
| Frame budgets | `ObjectWorkQueue.RunQueue` / `PersistentObjectWorkQueue[ListBacked].RunList` budget → ∞ (drain per call) | 34 closed runners |
| RNG | `Random.InitState(seed)` at mod load, at `Bootstrap.StartServer` and at the start frame; parameterless `new System.Random()` → seeded; `BuriedItems.Random` reseeded | 4 `new Random()` sites |
| Navmesh | `RustNavigation.Load/RebuildDefaultNavmesh/RebuildTilesInBounds` forced `synchronous` (background tile builds finished at wall-dependent frames); `DetNavDefer` builds the synchronous tiles in parallel, `<save>.navmesh` cache (§ Cost) | 3 |
| End | frame N: blocking save → `det-end.sav`, tap closes | — |

Gotchas met:
- Patching JITs callers, which runs static constructors: arming at mod load opened FileStorage
  for the default identity (save load then failed). Arm in a `Bootstrap.StartServer` prefix.
- A frozen boot clock hangs `WaitForSecondsRealtimeEx` and `LeanTester` (load waits): not rewritten.
- `SaveClockTap` (`RSF_TAP_RAND`) has its own transpiler on `BasePlayer.Save`'s
  `timeUntilLoadingExpires` read, which still reads wall time: the 4 `loadingTimeout` diffs
  below are this tap artifact, not vanilla.

Diagnostics (all off by default): `RSF_DET_RANDLOG=1` draw census (`det-rand.jsonl`: every
game-assembly method calling `UnityEngine.Random`, 565, plus 250 Unity messages and the invoke
handlers' `DoTick`; draws nothing owns come out as `unlogged before:<method>` /
`unlogged phase:<player-loop phase>`), `RSF_DET_INVOKES=f0-f1` (due invokes per frame),
`RSF_DET_DUMP=1` (per-entity hash), `RSF_DET_START_SAVE=1`, `PASSIVE=1` (same logging on
vanilla's own clock: the baseline).

## Results: no players

Small map = `out/m2-26139947` save (size 1000, 995 saved / ~1040 live entities). Big map =
hunt-15 s32 `window.end.sav` (size 2000, ~8.3k entities, bot-built foundations, boxes,
corpses, backpacks, livestock). Diff = `replay statediff A B` with an empty allow-list.

| Pair (same seed) | game time | paired equal | missing / extra | differences |
|---|---|---|---|---|
| small, passive (vanilla clock) | 80 s vs 87 s (19200 frames) | 918 / 965 | 62 / 70 | 276 |
| small, det, 20 s (r4) | 20 s | 1036 / 1040 | 0 / 0 | 4 (tap artifact) |
| small, det, 600 s (L a/b/c, 3 pairs) | 600 s | 998–1000 / 1039 | 1–2 / 1–2 | 61–65 |
| small, det, start save (i5) | 0 s | 991 / 995 | 0 / 0 | 4 (tap artifact) |
| big, det, 600 s (B a/b) | 600 s | 8070 / 8159 | 128 / 124 | 1821 |

Small map 600 s, what still differs (every pair): the deep-sea RHIB convoy (3 `rhib.deepsea` + 15
passengers + crew + storage: pos/rot/network group; Buoyancy + PhysX bodies), 1–5 door flags
(underwater labs vents, NPC-driven), 1 rabbit spawn, 2 vending `timeToNextSalesUpdate` (≤ 704 ulps).
Everything else (~1000 entities incl. scientists, turrets, loot, oil rig puzzle) bit-identical.

Big map 600 s: backpack contents (corpse → backpack at despawn: item UIDs/order), trash-pile
loot (UIDs, cooktime), livestock (`overgrazedarea`, cow `needs`, positions), horses (pos.y ≤ 260
ulps), relationship `timeSinceSeen`. Random stream parts at frame 2 (census not run there).

Random stream (census, small map): runs stay draw-identical for 2–22 s, then part. First
parting frame per pair: 10, 11, 145, 145, 146, 160, 292, 292, 708 (of 640–19200). After the
census owned every draw (no `unlogged` records), the parting draw is always
`InvokeHandlerBase.DoTick`: a different number of `InvokeRandomized` jitter draws that frame.
`det-invokes.txt` (frames 140–300): the two runs' due lists differ in order and in due times
(e.g. `AutoTurret.ServerDo` 1464 at 4.3718 vs 4.3624 s). Normalizing the lists at the start
frame did not help (§ Invoke normalization).

Entity hash at frame 0 differs in every pair: 28 oil-rig `sirenlightorange`, 2
`oil_rig_radiation`, 1 `alarmsound` (unsaved transforms/flags); saves at frame 0 are equal.

## Results: one scripted bot

`box-open` script, `FPS=32` cap, loopback auth (2 runs). The bot's packets land on wall-clock
frames: first `in` packet at frame 57 vs 67 after start, 164 vs 158 packets. Random parts at
frame 64 (the join). End: 955 / 1005 paired equal, 41 / 44 missing/extra, 292 differences —
same order as the passive baseline. With a client, vanilla needs frame-stamped input (a driver
that holds each packet until its frame), the way the lockstep replay feeds ours.

## Time warp

Same save, dt 1/32 vs larger steps, compared at equal game time (600 s):

| | wall for 600 s game (boot excluded) | equal / paired vs dt 1/32 | missing / extra |
|---|---|---|---|
| small, dt 1/32 (census on) | 90 s (6.7×) | — | — |
| small, dt 1/16 | 47 s (12.8×) | 942 / 964 | 76 / 70 |
| small, dt 1/8 | 28 s (21×) | 939 / 961 (vs 1/16) | 73 / 73 |
| big, dt 1/32 | 155–219 s (2.7–3.9×) | — | — |
| big, dt 1/8 | 78 s (7.7×) | 8062 / 8149 | 138 / 131 |

The noise floor (same dt, B pair) is 8070 / 8159, 128 / 124. Diffs under warp that the noise
pair does not have (big map): livestock positions and `needs` (needTick ≤ 786432 ulps,
needValue), livestock timers, horse poses (≤ 14673 ulps), trash-pile `countdownTimeRemaining`
and `dataFloat` (12 ulps), vending timer, relationship `timeSinceSeen`. Not in that set:
decay, corpse/backpack despawn, item-drop despawn, loot respawn counts — timer outcomes
survive a 4× step; per-frame integrations (`x += dt`, needs, AI steering, physics) do not,
and a bigger step also changes the jitter-draw interleave, so RNG consumers move with it.
Warp works for timer-driven systems if both servers run the same dt; it is not equivalent to
dt 1/32.

## Stage 2: the remaining splits were boot order

Method: `RSF_DET_INVOKEREG=1` (`InvokeRegLog.cs`: every QueueAdd/QueueRemove from the start
frame with frame, sender type, owner net id, method, delays, Random state, callers), the frame-0
pending list (`RSF_DET_INVOKES=0-N` lists everything at its first frame), the census; pairs
compared record by record. Registrations after start were identical in every pair; each parting
traced to state that boot built in load order (async asset loads, Unity Start order) and that
survived into the start frame. Fixes, all at the start frame and on by default
(`RSF_DET_NORMALIZE=0` turns the first three off):

| # | Cause | First seen | Fix |
|---|---|---|---|
| 1 | Invoke list order from boot, and `PuzzleReset.Start`'s `Random.Range(0,1)` initial delays drawn in Start order (24 unnetworked senders) | DoTick jitter count, frames 1–10 | `InvokeOrder`: list sorted by sender type, method, place (hierarchy path + position; a vehicle: `#net id`), net id; since stage 3 every repeating invoke is due at FNV(type/method/place) × repeat (ours computes the same), one-shots keep their due |
| 2 | `InvokeHandlerBase.nullIndex` (RemoveExpired's 50-per-frame dead-sender sweep) carried over from boot | dead senders removed at frame 129 vs 132/135; DoTick at 145–200 | reset to 0 with #1 |
| 3 | `SpawnHandler.SpawnGroups` order (SpawnGroupTick spawns one group per frame in list order) and each `SpawnGroup.spawnClock` time drawn at boot | loot rolls at frame 160 | `SpawnOrder`: list sorted like #1; clock = now + delta + FNV phase × variance |
| 4 | `PuzzleReset.GetSpawnGroups` = `Vis.Components` overlap: PhysX broadphase order follows collider load order | spawns at frame 160 (1 run of 3) | result sorted once per cached list |
| 5 | Buoyancy / BoatAI draw counts follow PhysX state | Buoyancy draw at frame 1734 | `RandIsolate`: those types' Random callers (7 methods) draw from per-type streams, InitState(seed ^ FNV(type)) at start; census sees the global stream only |
| 6 | `Guid.NewGuid` (respawn ids) | 1 field in bot saves | DetClock rewrite: seeded per call since start |
| 7 | SaveClockTap's own realtime read | 4 `loadingTimeout` | reads DetClock when armed |

Gotchas met: `out/tap-bin/<build>` is shared by every checkout and msbuild skips the copy when
another checkout's DLL there is newer, so a run deployed someone else's tap (now `TAP_BIN`,
determinism-run.sh uses `out/tap-bin/determinism`). Editing the tap while a batch runs mixes
DLLs between its runs. 1 boot of ~30 crashed natively in Unity before the mod armed (rerun).
Waiting at start for Unity navmesh builds (`RSF_DET_NAVWAIT=<s>`) is off: one small-map
monument never reports done, and no parting traced to it.

Results (small map, dt 1/32, seed 1; "draws" = census records, saves via `statediff`, empty
allow-list):

| Runs | Game time | Draw stream | End save |
|---|---|---|---|
| r4 a/b (#1) | 50 s | identical (17,045) | — |
| r6 a/b (#1, #3) | 600 s | parts at frame 1734 (Buoyancy) | 988 / 1027 equal, convoy + doors |
| r9 a/b/c (#1–3, #5) | 600 s | a = c identical (1,026,656); b parts at 160 (#4) | a/c: 1029 / 1033, 4 = #7 |
| r10 a/b/c (#1–7) | 600 s | all identical (990,700) | 1034 / 1034, 0 differences, every pair |

Wall time: ~150 s per 600 s run including a ~50 s boot (~6.5× after boot). The census adds ~10%.

## Frame-locked input (`InputLock.cs`)

A live client's packets land on wall-clock frames, so two runs see them at different frames.
`RSF_DET_INPUT=record` writes every packet the server processes from the start frame
(`Raknet.Server.ProcessRead` prefix, post-decrypt) as (frame, connection ordinal, bytes) to
`det-input.bin`. `RSF_DET_INPUT=replay:<file>` makes the live client a connection holder: its
RakNet new-connection packet is held to the recorded join frame (the frame loop stalls in
`BaseNetwork.Cycle` if it is late), its own game packets are dropped, and the recorded packets
are applied on its connection at their recorded frames (`NetRead` built from the bytes, then
`ProcessRead`). So the input is "record once, replay many"; the live bot's behaviour after
the join is irrelevant as long as it stays connected.

Measured: `box-open` bot (loopback auth, FPS 32), 2400 frames, 162 recorded packets. Replays
of one recording: p2/p3/p4 identical (168,917 draws), p12/p13/p14 identical (161,213 draws);
end saves 1043 / 1044 equal (`respawnId`, then fixed by #6). Before #2, 1 replay in 3–4 parted
at frame 200–207. A recording made before #1–#7 replays fine on the new mode (frames are
relative to start; the server's replies differ, the input does not). Join stalls (live join later
than recorded): 0–1 frames.

## What still differs, by cause

| Cause | Where seen | Fix in vanilla mode | Size |
|---|---|---|---|
| Overlap/raycast result order against boot-loaded colliders, beyond #4 | not seen in 600 s idle or the bot window | sort per call site when one shows | per site |
| Load-order of unsaved monument props | frame-0 hash: sirens, alarms; boot-spawned net ids (RadiationSphere 3489 vs 3492) | none needed (not saved; ids only key ordering, see #1) | — |
| Live client without a recording | record runs | record once, replay (§ Frame-locked input) | — |
| Big map, AI-heavy windows | not re-run in stage 2 | re-measure with r10's mode | 0.5 d |
| AntiHack / netcode wall time | bot replay: none seen (net layer keeps wall time; AntiHack reads `TimeEx` → frame clock) | — | — |

## Stage 3: ours on vanilla's frames (branch fix-lockstep)

`+rsf.lockstep <dt>` (stage 2: one frame per dt, DetClock's clocks) now also, at the start frame
(`determinism/start.rs`, the step after boot = vanilla's frame 0, invoke clock 0):

- **One Unity stream** (`rand/shared.rs`): `InitState(+rsf.detseed, default 1)`; every unpinned
  draw takes it (log `gen: shared`, real Unity states).
- **Vanilla's InvokeHandler** (`entity/invoke_handler.rs`): one list, swap-remove,
  QueueAdd/QueueRemove, LateUpdate's ApplyRemoves/ApplyAdds/DoTick/RemoveExpired, the jitter
  `Random.Range(-random, random)` in list order. Gotcha: Mono sums `time + repeat - late % repeat`
  in double and rounds once (`reschedule`; f32 math missed 2 of 6 sentries at frame 1).
- **Start list**: `start::TABLE` (class → randomized repeating invokes registered unconditionally
  at spawn/load), sorted by vanilla's key, due = Phase(type/method/place) × repeat. 45 entries,
  all dues bit-equal to vanilla's and in the same relative order (l3 frame 0).
- **Census fill** (`+rsf.detfill <det run>`): before each draw the stream takes the state vanilla
  had before its draw of the same key in the same frame; the systems ours lacks then cost
  nothing downstream. Census loader (`determinism/census.rs`, shared with randdiff): each draw
  belongs to the innermost record whose walk holds it, records on a reseeded stream (spawns
  save/restore `Random.state`) are their own top level; DoTick draws are keyed by invoke when
  the reschedule + that draw's jitter equals the due vanilla listed at the invoke's next run
  (det-invokes.txt, now with repeat/random/place).
- **Input** (`+rsf.detinput <det-input.bin>`, `determinism/input.rs`): InputLock's records fed
  at their frames on a synthetic connection, no network.

Results (vanilla l3 / bo1 under the stage-3 tap; ours `+rsf.lockstep 0.03125 +rsf.detfill`):

| Run | Ours' draws | Equal to vanilla (key, frame, order) | First key ours parts on |
|---|---|---|---|
| idle, 900 frames | 6,000 (10 jitter keys) | all 6,000 | none ported; first vanilla-only key: frame 1 `NetworkPositionTick` jitter |
| box-open replay, 1200 frames (vanilla 78,794 draws) | 8,056 | all jitter keys; join parts at 582 | `ServerMgr.FindSpawnPoint` (ours 2 draws, vanilla's are `Element.get_RandChild` 27 + `SpawnDistribution.Sample` 3), `LifeStoryUpdate` 583, `TeamUpdate.invoke` 615 |

Without the fill, ours parts at frame 1 draw 0 (vanilla's first jitter is a crab's
`NetworkPositionTick`). Vanilla's idle 900 frames, 50,839 draws; what ours lacks, by size
(unported unless noted):

| Draws | Key | System |
|---|---|---|
| 23,576 | DoTick `BaseEntity.NetworkPositionTick` | entity registration: needs `syncPosition`/`PositionTickRate` per prefab in truth (not extracted) |
| 7,277 | DoTick, unkeyed | action draws the census records no caller for (mostly spawns at 32, 145–160) |
| 6,093 + 2,359 + 1,176 + 187 + 137 + 118 + 84 | `NPCPlayer`/`BaseAIBrain.TickMovement`, `RefreshColliderSize`, `State_Patrol`, `HumanPathFinder`, `RustNavMeshAgent`, `Trans_ElapsedTimeRandomized`, `TimerAIEvent` | AI + NPC spawns (SpawnHandler populate) |
| 446 + 266 + 207 + 207 + 122 + 118 + 115 + 88 | `FillLoot`, `SubCategoryIntoContainer`, `SpawnGroup.*`, `DecayEntity.ServerInit`, `StartLootRefreshCountdown`, `RadialSpawnPoint` | SpawnHandler/SpawnGroup populate |
| 291 | `JunkPileWater.UpdateNearbyPlayers` | junk pile water (ours has the invoke cadence only) |
| 285, 166, 113, 84, 74, 28, 26, 23 | DoTick `TrainSignal`, `RidableHorse.UpdateClients` (ours loads no horse), `ClanManager`, `NPCVendingMachine.Refill` (`RefillTime` per prefab), `PuzzleReset` (unnetworked), `PowergridManager`, `TeamUpdate`, `NPCShopKeeper.Greeting` (boot-random amplitude) | registrations not in TABLE |
| 197, 87, 81 | `VehicleTerrainHandler`, `EntityFuelSystem.HasFuel`, `RidableHorse.MovementsUpdate` | vehicle FixedUpdate |
| 80 | `AutoTurret.IdleTick` | ours' idle sweep runs on replay pins only; `ServerThink` not registered |

Not yet ported in lockstep: FixedTime/Unscaled handlers (7 FixedTime entries, no jitter), ours'
own `entity::invoke` one-shots (still `take_due` order), work-queue order, SpawnGroup clocks.

## Stage 4: spawn (branch fix-spawn)

- **Position tick**: truth `components.json` carries `syncPosition`/`positionTickRate`/
  `positionTickFixedTime` per prefab (383 prefabs); `start.rs` registers BaseEntity.ToggleNetworkPositionTick's
  `InvokeRandomized(rate, rate − 5 %, 5 %)` (each argument rounded once from double), plus
  NPCPlayer TickMovement/OfflineMetabolism and NPCShopKeeper.DelayedSleepEnd. Start list 74/74
  bit-equal. Still missing: entities ours lacks (ScientistNPC2/ScientistNPC/TunnelDweller/
  ItemPickup spawns, HotAirBalloon's runtime toggle) and crates vanilla kills and respawns at 42 ticks.
- **Join**: `populate/player_spawn.rs` = SpawnHandler.GetSpawnPoint over the `CharDistribution`
  (`NextPowerOfTwo(size/2)`, `CharacterSpawn` filter from spawns.json) with the 50 m monument
  clearance (`world/monuments.rs`, truth `monuments` dumper: MonumentInfo Bounds per monument
  prefab, run on the world: `SEED=12345 SIZE=1000 RSF_TRUTH_ONLY=monuments`). Gotcha: vanilla's
  second FindSpawnPoint fails 15 Sample tries next to the first spawn: ServerInit's
  EnablePlayerCollider makes the dead player's capsule hit `RadiusCheckMask`. Draws now in
  vanilla's places: ServerInit (RefreshColliderSize, 13 MetabolismAttribute.Reset), PlayerInit
  (StatSave invoke), RespawnAt (metabolism before StartHealth), EndSleeping (InventoryUpdate
  repeat; lockstep InvokeHandler TeamUpdate/UpdateClanLastSeen/InventoryUpdate, also for the
  shopkeepers' DelayedSleepEnd), RefreshColliderSize's 0.25 ± 0.05 s timer. A lockstep step runs
  LifeStoryUpdate after the frame's messages (Net.sv.Cycle precedes BasePlayer.ServerCycle); a
  real-time step keeps it before them.
- **Fill** seeks the first untaken census draw of a key within the frame in any order (ours'
  invoke list order differs where vanilla's holds entries ours lacks).

Box-open with fill: every spawn/join key equal (RandChild 27, Sample 70, Metabolism, StartHealth,
LifeStoryUpdate, EndSleeping 5/5, StatSave at 793, TeamUpdate first at 615); keys still part only
by net id (ours' bot 3487, vanilla's 4786: vanilla's SpawnGroup.SpawnInitial at frame 32 spawns
~1,300 entities and items first). Idle without fill: ours 13,375 of vanilla's 50,839 draws;
frame 1 parts at draw 17 of 18 (an unkeyed DoTick action draw).

Next (SpawnHandler as a system): the frame-32 burst is 19 `SpawnGroup.SpawnInitial` one-shots
(`forceInitialSpawn`, Invoke 1 s), `NPCSpawner.SpawnInitial`, `ProceduralDynamicDungeon.InitSpawnGroups`
and `PuzzleReset.ResetTick` (10 ± 0.5 s): GetPrefab/GetSpawnPoint/RadialSpawnPoint draws, then
each entity's ServerInit draws (LootContainer.FillLoot/SubCategoryIntoContainer, DecayEntity,
NPCPlayer + loadout) and net ids (items take ids from the same counter). Data: truth
`spawngroups` dumper (scene SpawnGroups with points, IndividualSpawners, PuzzleResets; run on the
world). NPC spawn points need navmesh sampling (`RustNavMeshHelpers.SamplePosition`): pin those.

## Systems (porting-plan § System order): direct vs pins

| # | System | Direct comparison? | Why |
|---|---|---|---|
| 1 | Electricity | direct | no RNG, no physics; IOEntity realtime reads are on the frame clock |
| 2 | SpawnHandler, collectibles, ore, PuzzleReset | direct, with ours on the start-frame rules + full draw-order port | vanilla spawns and loot identical over 600 s (stage 2) |
| 3 | Farming | growth/genes direct at equal dt; livestock needs/movement need pins | needs integrate per frame and follow AI movement |
| 4 | Small deployables (ovens, vending, mailboxes, …) | direct | timers; vending timer diffs ≤ 704 ulps only under warp |
| 5 | Player AutoTurret | direct (no physics targets) | NPC turrets stayed identical in all small-map pairs |
| 6 | Events: heli, CH47, cargo, deep sea | decision layer direct; vehicle poses pinned | vanilla's deep-sea convoy is now bit-identical run to run (PhysX is deterministic given identical inputs); ours has no PhysX boats |
| 7 | AI decision layer | direct for scientists (navmesh now synchronous: identical 600 s); animals pinned | livestock/horse movement diverges |
| 8–9 | Vehicles, PhysX | pins | multi-body PhysX |
| 10 | Remainder | direct | — |

## Cost (2026-11-19, fix-det1)

Bisected with `RSF_DET_OFF=clock|queues|nav|hash` on the doors scenario (FRAMES=800, small-map save,
load average ~10; boot = process start → start frame, frames = start → frame 800):

| det part | boot s | frames s | where |
|---|---|---|---|
| all (master) | 46.0 | 19.4 | — |
| synchronous navmesh | **22.7** | 4.5 | save load: 777 synchronous rebuilds of 101 oilrig/lab tiles (map 2.9 + save 12.0 + limits 1.5 s); default navmesh, 3207 tiles one at a time, 9.0 s; frames: per-spawn tile rebuilds |
| DetClock | ~3–6 | ~1 | patching 531 callers (2.4–4.1 s) |
| WorkQueues, entity hash | within noise (±3) | within noise | — |

Fixes (outputs checked against master runs on the same inputs):
- `DetNavDefer.cs`: a synchronous tile enqueue collects geometry at once but builds later, in parallel
  (≤ 8 threads), adding tiles in request order; a re-requested tile builds once. Windows: the
  synchronous `RustNavmesh` constructor, one `RebuildTilesInBounds` call, and boot's
  `SaveRestore.Load` (with a read guard on every tile-reading `RustNavmesh` method).
- `<save>.navmesh` cache (tools/tap-run.sh): the first det boot of a build/.sav/.map saves its start
  frame's navmesh; later boots load it (`.key` = build + sha256 of .sav and .map). `NAVCACHE=0` builds.
- Tried and dropped: background builds through boot plus a start-frame wait for them. The wait frames
  run frame-driven work (spoil queue, Gen2 FSM states) before start: rand.jsonl differed.

Result (master → fix-det1, same install and port, back to back): doors boot 76 → 54 s, wall 117 →
95 s (load ~20); ai (FRAMES=2500) boot 61 → 34 s, wall 276 → 218 s; vehicles (FRAMES=2900) boot
71 → 40 s, wall 276 → 243 s. Navmesh share of boot: 38 s → 2.4 s. det.jsonl, rand.jsonl and
det-end.sav byte-identical in every pair; probe.jsonl identical (doors), identical except Detour
poly ref values (ai: tile slot/salt bits; two master runs differ in 8.9k of 647k records there
too), uncapped fns identical (vehicles; capped fns follow the per-wall-second cap, and
`TOD_Sky.get_IsNight` counts boot frames, which follow wall time). The
remaining frame cost is not a det part (nav off: 14.9 s, libmono-heavy); not bisected further.

## Reproduce

```
tools/locked.sh vanilla sh tools/determinism-run.sh   # env: OUT=out/det/<name> FRAMES DT SAVE SEED SIZE …
#   + RSF_DET_RANDLOG=1 RSF_DET_INVOKEREG=1; bot: RSF_DET_INPUT=record, later replay:<OUT>/det-input.bin,
#   with LOOPBACK_AUTH=1 FPS=32 and `rsf-client bot --auth loopback --script data/repro/box-open.txt`
#   started once det.jsonl has its "start" line
replay statediff out/det/A/det-end.sav out/det/B/det-end.sav --allow <empty file>
replay randdiff out/det/A <ours randlog.jsonl>   # ours: +rsf.lockstep 0.03125 +rsf.randlog <path>
#   [+rsf.detfill out/det/A] [+rsf.detinput out/det/B/det-input.bin]; A needs RSF_DET_INVOKES=0-<frames>
```
Run batches under one `locked.sh vanilla` hold: each run re-queues otherwise. Per-frame and
census/registration pair compares (`det.jsonl` fields, record-by-record) are still scratch
scripts; T4 proper should fold them into `replay` (`replay detdiff`).
