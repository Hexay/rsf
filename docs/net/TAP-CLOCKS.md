# tap — random draws and clock records (`rand.jsonl`)

Part of docs/net/TAP.md (the tap mod, `tools/tap/`).

## Random draws

Random draws (`RandTap.cs`; off with `RSF_TAP_RAND=0`): `UnityEngine.Random`'s draws are
InternalCalls Harmony can't patch, so a prefix/finalizer on a curated list of vanilla methods (the
sites rsf-server ports, `RandTap.Sites`; missing ones are logged) reads `Random.state` around each
main-thread call and writes `HarmonyMods/rsf-tap/rand.jsonl` beside `tap.jsonl` (the packet format
is untouched): `{"t":<unix s>,"site":"Type.Method","depth":<open recorded calls>,"s0":[4 u32],
"s1":[4 u32]}` per call that drew. At server start one `{"t",…,"cal":[{"op","v":[f32 bits],"s"}]}`
line holds seeded outputs of every Random API (state saved and restored), the test vectors for
`rsf_server::rand::unity`. `rand-done.json`: calls, records, ms spent. Replay: docs/net/replay/HOW-IT-WORKS.md
§ How it works (Pins) `draws`. `RSF_TAP_RAND_SITES=<Type.Method,…>` records extra sites for one capture (a fresh
boot's `NPCPlayer.EquipLoadout`/`BasePlayer.StartHealth`, pinned into ours' fresh run as a
draws-only `+rsf.pins`: docs/server/NPCS.md § Fresh boot). Cost (staging 26139947, M2 save, relay, boot + 120 s): 1,768 calls, 1,484 records,
9.6 ms total.

## Clocks

The same file takes BallistaGun's wall-clock aim timing (`AimTickTap.cs`):
`{"t","aim":"tick","ent","user","dt":<f32 bits>}` per `RotateBallista` and `{"t","aim":"input",
"ent","user"}` per `UpdateManualAim` (`user` = the rider, 0 = none) — pins `ballista_ticks`.
And world clocks (`ClockTap.cs`, `{"t","clock":kind,…}`, dt as f32 bits): `turret` per
`AutoTurret.IdleTick` (`ent`, `dt`, `aim0`/`target0`/`fwd`, a retarget's `s0` + `target`),
`turret_send` per `SendAimDir` run, `decay` per `MonumentBlocker.DecayTick`, `vending` per
`NPCVendingMachine.HourCheck` with dynamic pricing (`dt` = `lastHourCheck`), `horse_decay`,
`relations` per `RelationshipUpdateQueue` job that updates (`user` SteamID, `dt`, `rt` =
realtime), `loot` per `StartLootRefreshCountdown` (`dt` = length), `dung` per dung timer start
(`dt` = duration), `terrain` per player in AntiHack's terrain time slice that frame (`user`,
`ent`, `f` = frameCount; tools/replay terrain_gate.rs); the spoil and
livestock-needs work queues batched per frame and dt (`ids`, needs `flags`), `shuffle` per
`StackOfCards.ShuffleDeck` (`ShuffleTap.cs`: `ent` = cards in the deck, `rts` = its
`RandomNumberGenerator.GetInt32` results, OS randomness no state replays) — pins
`clock_ticks` (`rsf_server::clocks`, docs/server/PERSISTENCE.md § Disk form). `HerdTap.cs` adds
the livestock FSM's decisions in the same format: `herd_state` (state entry + pose), `herd_blow`
(a Kick/KickBehind/Headbutt `DoDamage` about to run: `other` = the senses' target, 0 = none, its `pos`/`rot`;
captures since fix-gen2fsm5), `herd_flag`
(a flag setter's change), `overgraze` spawns, `depleted_kill`, `herd_familiar` (the senses'
`AddFamiliarity` credit: `other` player, `dt` seconds) (docs/server/ANIMALS.md § Livestock).
At every `rsf.mark`, `LivestockTap.cs` writes `livestock_cond` per LivestockAnimal (dead too):
`label` (the mark), `ent`, `unsent` (`conditionUnsentHealth` bits, unsaved), `decay`
(`DecayStarted`, saved: a cross-check); the start mark's lines pin `clock_ticks.livestock_cond`
(tools/replay clock_ticks/livestock.rs; captures after 2026-11-23). `GrazeTap.cs` writes
`overgraze_cell` per `OvergrazedArea.GrazedCells` entry (static, unsaved) in enumeration order:
`label`, `cell` [x, z], `count`, `last` (the Time.time LastGrazed holds, bits) → `clock_ticks.overgraze_cell`
(clock_ticks/graze.rs; captures after 2026-11-24). `FishTap.cs` writes `fish_order`, `FishLookup.AvailableFish`
(static, unsaved: every `LoadFish` shuffles it): `label`, `fish` (itemids in array order), `last` (`lastShuffle`'s
Time.time bits) → `clock_ticks.fish_order` (clock_ticks/fish.rs; captures after 2026-12-27), which
`weapons::fishing::seed_order` installs as the window opens. A fishing window replays with `+rsf.physx 1 +rsf.framegrid 1`.
Clocks read while serializing (`SaveClockTap.cs`): `save_rt` per entity whose `Save` reads
realtime (BasePlayer, ResearchTable, MixingTable, DudTimedExplosive, RelationshipManager) as `GetSaveCache` serializes it
(`ent`, `rt` = `realtimeSinceStartup` bits; one blocking save spans ~50 ms), and `frames`, each
frame's `Time.deltaTime` as `HalloweenDungeon.Update` adds it (`f` = first frame, `dts` = bits, a
run of ≤ 1024 consecutive frames, flushed before every `save_rt` so file order says which
frames' Updates a save saw) — pins `clock_ticks.save_rt` (with `fi`, the frame index) and
`clock_ticks.frames` + `frame_runs` (each run's start index and `tt`; `rsf_server::clocks::save_clock`,
`clocks::frames`). The reads `Save` makes after that prefix (µs–ms later, captures after
2026-11-10): `until`, BasePlayer.Save's `timeUntilLoadingExpires` (`until` = the RealTimeUntil's
target, `rt` = the realtime it read; a transpiler); SeenClockTap's `seen` (an
`UpdateAcquaintancesFor`'s `lastSeenTime` writes, `pairs` [other SteamID, bits], joined onto its
`relations` run, which then carries `seen`: replays take who it saw from `pairs`), `set_seen` (a `SetSeen`'s write) and `save_seen` (a disk save's realtime per
`ToProto`, `rts` in serialization order) — `notify::contacts_clock`, `save_clock::loading_read`.
ClockTap `inventory` (`InventoryClockTap.cs`: each `BasePlayer.InventoryUpdate` run, `user`) and
`tod_frac` (`TodClockTap.cs`, captures after 2026-11-18: `TOD_Time.timeFraction` bits at each disk
save's `EnvSync.Save`, `date` = the saved dateTime) — `entity::inventory_tick`, `metabolism::tod_phase`.
Realtime per frame and per subscription pass (captures after 2026-11-20): each `frames` run also
carries `rt` (its first frame's `realtimeSinceStartup` bits, DetClock's when armed) and `drts`
(each later frame's rt bits minus the previous frame's, so `len(drts) = len(dts) − 1`; floats
grow, so the deltas are ≥ 0); `subs` (`SubsClockTap.cs`) per `BasePlayer.UpdateSubscriptions`
call where any player passed its `entitybatchtime` gate, passes that send nothing included,
snapshot passes not: `{"t","tt","clock":"subs","f","rt","prev","pass":[SteamID…]}` (`rt` = the
`currTime` the gate read, FinalizeTickParallel's realtime mid-frame, µs–ms after the frame's;
`prev` = the previous call's; `f` = frameCount). Not pinned: tools/replay
`clock_ticks::realtime::{frame_realtimes, subscription_passes}`, `replay groups <dir> --passes`.
Cost (bigmap, one bot, 300 s, ~245 fps): +303 KB on a 43.5 MB rand.jsonl (4.1 B/frame), `subs` 631 B.
`RealReadTap.cs` (captures after 2026-12-28): `real_read`, the realtime reads (`rts`, in order) of one call of `state`:
`BasePlayer.TeamUpdate` (its `teamLifetime`; `user` = receiver), `RelationshipManager.CreateTeam` (`user` 0),
`SleepingBag.SetBagTimer` / `GetUnlockSeconds` (`user` = the player); `BasePlayer.LifeStoryStart`'s `Epoch.Current`
(`rts` = the uint `timeBorn`, not float bits); `ClanUtility.Timestamp` (`user` 0, `rts` = the milliseconds' high and low half,
`clans::db::Db::stamp`); at each mark, per team (`ent` = team id), its unsaved
`PlayerTeam.teamStartTime` (`rt`). `rsf_server::clocks::reads` feeds them to ours' calls in order.
Three more taps write the same record (captures after 2026-12-30): `SentryAimTap.cs`, each `AutoTurret.UpdateAiming` that turned
an NPC sentry's gun (`user` = the sentry, `rts` = dt, the gun's rotations before it, `aimDir`); `DecayOrderTap.cs`, at each
mark `ServerBuildingManager`'s decay cursors with the lists they point into (`user` 0); `TurretTriggerTap.cs`, each entity that
entered or left an AutoTurret's `targetTrigger` (`user` = the turret, `rts` = its net id), and at each mark the turret's
`lastScanTime`, `authDirty`, target and trigger contents. Recorded for a later reader: the same tap's `AutoTurret.TargetTick`, each look
at the target (`nextVisCheck`, whether it is visible), and `ReputationTap.cs`, at each mark whose turn `UpdateReputations` is at.
`FlameThrower.FlameTick` needs no tap: tools/replay `flame_ticks.rs` reads its step off the probe log's `Item.LoseCondition`
(a capture whose probes leave that function out has none, and ours' own clock runs).
`BodyTap.cs` (captures after 2026-11-10): `body`, a player's `eyes.bodyRotation` (`q`, f32 bits;
`user`; `state` = the reading site: `PlayerInventory.GetDropVelocity`, `BasePlayer.GetDropVelocity`,
`BasePlayer.CreateCorpse`, or `mark` for every player at each `rsf.mark`) — `entity::body_facing`;
`save_body`, each dropped item, bag and corpse Rigidbody as `SaveRestore.Save` starts (`ent`,
`pos`, `q`, `v`, `w`, `on` = sleeping): the save keeps Euler angles only (docs/server/PHYSX.md);
`launch`, each dropped item, bag and corpse as it spawns (`ent`, `item` = itemid or 0 for a
corpse, world `pos`, `q`, `v`, `w`, `max` = mass bits; postfixes on `Item.Drop`,
`ItemContainer.Drop`, `BasePlayer.CreateCorpse`, so a corpse's `v` precedes `OnKilled`'s push).
The replay adds `save_rt_user` and `until_user` (each replayed player's `save_rt` by SteamID),
`wall` (vanilla's wall − `Time.time` offsets, `warp::wall_offsets`: `Epoch.Current`) and
`frame_lag` (its 1 ms packet delay).

## Car shapes

`CarShapesTap.cs` (`RSF_TAP_CAR_SHAPES=1`, off by default): `carshapes.txt`, a modular car Rigidbody's PhysX
shape list at each `ModularCar.ModuleHurt` and its force accumulators around `DoExplosionForce`, read through
the native actor's vtable (format: the class header; findings: research/vehicles/car-sim.md).
