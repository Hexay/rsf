# T4 spike: deterministic vanilla (2026-11-11)

Plan item: research/porting-plan.md § T4. Build 26139947, Linux install clone
`rust-builds/26139947-determinism`, port 29280. Mode: tap mod `RSF_DETERMINISM=<seed>`
(`tools/tap/src/DetMode.cs` and neighbours), runner `tools/determinism-run.sh`.

**Verdict.** Idle vanilla becomes nearly reproducible: 600 s of game on the small map ends
with 998–1000 of 1039 entities bit-identical (passive baseline: 918 / 965 after 80 s), the rest
being the PhysX deep-sea convoy. The global Random stream still parts after 0.3–22 s through
invoke jitter, so RNG-consuming systems stay comparable only until then; finding that root is
the first follow-up. With a client, inputs must be frame-stamped. Time warp keeps timer
outcomes, not per-frame integrations.

## What the mode does

| Lever | How | Count |
|---|---|---|
| Frame step | `Time.captureDeltaTime = dt` (default 1/32 s); `fixedDeltaTime` stays 1/16 (FixedUpdate every 2nd frame) | — |
| Boot | `Time.timeScale = 0` from mod load to the server-start frame, so `Time.time` = 0.0 at start in every run (before: 1600–1700 s, boot frame count 30k–108k varies with disk) | — |
| Wall-clock reads | callers transpiled (Unity's getters are InternalCalls): `realtimeSinceStartup[AsDouble]`, `unscaledTime[AsDouble]`, `TimeEx.realtimeSinceStartup/currentTimestamp`, `DateTime.Now/UtcNow`, `Environment.TickCount`, `Stopwatch.GetTimestamp/Elapsed*`, `RealTimeSince/Until` operators (Mono inlines their IL past a patched body). Realtime = 3600 s frozen through boot, then 3600 + frame × dt; Stopwatch elapsed = 0 inside a frame | 514 methods, 765 call sites, 2.2–3.1 s at boot |
| Frame budgets | `ObjectWorkQueue.RunQueue` / `PersistentObjectWorkQueue[ListBacked].RunList` budget → ∞ (drain per call) | 34 closed runners |
| RNG | `Random.InitState(seed)` at mod load, at `Bootstrap.StartServer` and at the start frame; parameterless `new System.Random()` → seeded; `BuriedItems.Random` reseeded | 4 `new Random()` sites |
| Navmesh | `RustNavigation.Load/RebuildDefaultNavmesh/RebuildTilesInBounds` forced `synchronous` (background tile builds finished at wall-dependent frames) | 3 |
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

## Invoke normalization

`RSF_DET_NORMALIZE=1` rebuilds the invoke handlers' lists at the start frame (fixed order, due =
now + FNV phase × repeat). It found only 7 invokes there (current + pending lists): the entity
invokes that part (turrets' `ServerDo`/`SendAimDir`, `NetworkPositionTick`, brains'
`TickMovement`) register in the frames after start. Two pairs, 300 s: first parting frame 11
and 1; 943 / 961 and 933 / 970 equal — no better than without. Off by default. Next step
(0.5 d): log each registration (`InvokeHandler.Invoke*`: frame, sender, method, initial,
random, Random state) in two runs and find which registration's frame or draw differs; then
normalize at registration, not at the start frame.

## What still differs, by cause

| Cause | Where seen | Fix in vanilla mode | Size |
|---|---|---|---|
| Invoke registration order/jitter after start (root not isolated) | first RNG parting, frames 10–708 | registration log, then normalize at registration (§ Invoke normalization) | 0.5–1 d |
| PhysX bodies (Buoyancy, deep-sea boats, horses, dropped items) | rhib.deepsea convoy, horse pos | none (multi-body PhysX, porting-plan stage 10–13) | pins |
| Client packets on wall-clock frames | bot runs | frame-stamped input driver | 1–2 d |
| Load-order of unsaved monument props | frame-0 hash: sirens, alarms | none needed (not saved) | — |
| SaveClockTap's own wall read | 4 `loadingTimeout` | route its transpiler through DetClock | 0.1 d |
| Threads/jobs | none found beyond navmesh: batched raycast/overlap jobs return per-index results | — | — |
| GC | not observed | — | — |
| AntiHack / netcode wall time | not exercised (net layer keeps wall time; AntiHack reads `TimeEx` → frame clock) | — | with input driver |

## Ours: what lockstep frame comparison needs

1. **Frame step**: `sim::FRAME` is 1/240 s (`SERVER_FPS`); a `+rsf.det dt=1/32` mode stepping
   one sim frame per vanilla frame, `Time.time` = Σ dt as f32 (Unity accumulates `timeAsDouble`,
   `time` is its f32), FixedUpdate every `fixedDeltaTime / dt` frames from frame 0.
2. **Clocks**: realtime = 3600 + frame × dt; `DateTime` = 2026-01-01 + that; Time.time = 0 at
   the start frame.
3. **RNG**: one Unity xorshift (`rand::unity::UnityRandom`) seeded `InitState(seed)` at the
   start frame, drawn in vanilla's call order by every ported site — not per-site streams
   (`rand::SimStreams`). Any vanilla draw site ours lacks shifts every later draw, so the
   census (`det-rand.jsonl`, 565 caller methods, ~1.7k draws/s idle small map) is the oracle:
   the first site where ours' draw log parts is a named port gap (`replay randdiff`-style).
   Idle small map uses 52–76 draw sites; `RefreshColliderSize`, `Element.get_RandChild`
   (spawn distributions), `DoTick` jitter, loot, NPC radio chatter dominate.
4. **Invoke scheduling**: vanilla runs due invokes in list order (registration order) with
   the jitter drawn in that order; ours runs
   `take_due` sorted by net id then time (`entity/invoke.rs:100`) and has no jitter draws. Needs a
   global sequence + the jitter draw.
5. **Work queues**: drain-all per run in `ServerMgr.Update`'s queue order (ServerMgr.cs
   1025–1617).
6. **Boot**: ours loads the same save and runs the same start-frame population (SpawnHandler
   fill at ~4.5–5 s, frames 145–160).

## Systems (porting-plan § System order): direct vs pins

| # | System | Direct comparison? | Why |
|---|---|---|---|
| 1 | Electricity | direct | no RNG, no physics; IOEntity realtime reads are on the frame clock |
| 2 | SpawnHandler, collectibles, ore, PuzzleReset | direct once the invoke parting is fixed + full draw-order port | spawns identical until the first RNG parting |
| 3 | Farming | growth/genes direct at equal dt; livestock needs/movement need pins | needs integrate per frame and follow AI movement |
| 4 | Small deployables (ovens, vending, mailboxes, …) | direct | timers; vending timer diffs ≤ 704 ulps only under warp |
| 5 | Player AutoTurret | direct (no physics targets) | NPC turrets stayed identical in all small-map pairs |
| 6 | Events: heli, CH47, cargo, deep sea | decision layer direct; vehicle poses pinned | deep-sea boats diverge (Buoyancy/PhysX) in every pair |
| 7 | AI decision layer | direct for scientists (navmesh now synchronous: identical 600 s); animals pinned | livestock/horse movement diverges |
| 8–9 | Vehicles, PhysX | pins | multi-body PhysX |
| 10 | Remainder | direct | — |

## Reproduce

```
tools/locked.sh vanilla sh tools/determinism-run.sh   # env: OUT=out/det/<name> FRAMES DT SAVE SEED SIZE …
replay statediff out/det/A/det-end.sav out/det/B/det-end.sav --allow <empty file>
```
Per-frame compare (`det.jsonl`: tt, dt, Random state, entity count, hash every 32 frames) and
census compare were scratch scripts; T4 proper should fold them into `replay` (`replay detdiff`).
