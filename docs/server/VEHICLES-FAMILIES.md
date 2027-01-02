# Vehicles: horses, boats, MLRS, trains, car modules, vendor

Index: VEHICLES.md. Engines and fuel of every family: VEHICLES-ENGINES.md.

## Horses (`rsf-vehicle` `horse.rs`, `horse_input.rs`, `horse_move.rs`; server `engine/horse.rs`)

A spawned `RidableHorse` runs the model: `ServerInit` (breed draw, wild single saddle
`Reserved9`, the decay draw; `UpdateClients` 0.333 ± 0.1 and `HorseDecay` as lockstep invokes),
`PlayerServerInput` (driver's `PlayerHorseInputProvider`: throttle, steer and its down time,
SPRINT press → `IncrementGait`, release at a gallop → `RetrogradeGait`, held 1 s steps, the DUCK
double tap within 0.25 s), `UpdateStamina`/`ReplenishStamina` (gallop drain halved on Road|Rail,
replenish moves core into stamina; full → forced `CLIENT_HorseUpdate`), and the fixed step
(`horse_move`: ragdoll stop, sleep after 5 s unridden, gait drop by speed and terrain roughness,
`UpdateOnTerrain`/ground-normal/`AutoAvoidObstacles` timers and their draws, the steer-only
throttle after 1 s, standing on a double tap with `CLIENT_Stand`). `MaxMounted` (Reserved11) is
the saddle's capacity (double 2, single 1). The body (forces, ground rays, normal variation,
obstacle casts, `IsStandCollisionClear`, velocity) is the engine's (`Env::horse_body`); the world
check pins it from vanilla's ` p=` dumps, else a resting body. Saved horses (and balloons) are
restored, in windows too (`entity::saved` defer_reason): their pinned tracks move them, storage
capacity is the saved `numStorageSlots`, health is clamped to the breed's max; a window replay's fresh horse takes the draws and the saddle but runs no model (its body is a
pinned track, its `CLIENT_HorseUpdate`s are pinned).
Hitching to a trough and eating from it: `vehicle/horse_hitch.rs` (a meal starts at the first flag change after the hitch, as in vanilla).
Not ported: food dropped before a horse, a meal's modifiers and dung, towing, collision damage, swimming forces, the ragdoll.
World check: data/scenarios/horse.txt (circle at a walk, sprint to a gallop and release, coast,
double tap stand, reverse, steer alone, dismount, sleep; dumps add ` r=` model and ` p=` body),
`task horse:world`. Vectors: data/vector-probes/horse.toml
(`PlayerServerInput`, `UpdateStamina`, `ReplenishStamina`). Gotcha: a gallop into rough
ground or a slope ragdolls the horse (flags 0x200000): keep the circle on flat field.

### Horse decay (`clocks/horse.rs`)

`RidableHorse.HorseDecay` (60 ± 6 s invoke, from 10 min of uptime) lands on the restored horse
(a `Hurt`) or a dormant record (`clocks::horse::Target`): `MaxHealth / ridablehorse.decayminutes`, halved outside
(`IsOutside` from the bounds centre; a dormant record has no colliders, any hit is a roof). A replay
runs it on vanilla's recorded runs (ClockTap `horse_decay`: `MaxHealth` — breed data is not in the
truth — and the unsaved lastRiddenTime / lastEatTime / nextDecayTime). A capture older than
2026-11-05 has none: there a horse's probed `IsOutside()` (only HorseDecay calls it, past its
gate; tools/replay `decay_ticks.rs` `vehicle_decay`, dropped for a horse ClockTap recorded) is the
run, with vanilla's outside result (`horse::decay_recorded`); `MaxHealth` = `maxHealthOverride`,
else `startHealth × breed.maxHealth` from truth `horse.json` (`truth::horse`; Bay 1.1, the rest
1.0; none: no decay). Pinned: `vehicles3-horsedecay` (8 horses ×2, bit-exact).

## Player boats (`rsf-vehicle` `player_boat/`)

Engine-free, vector-checked (data/vector-probes/playerboat.toml on data/scenarios/playerboat.txt):
`CheckForPlayersAboard` (`AnyPlayersOnBoat` a leaf: driver, block
`TriggerParent`s, ramp/plank/ladder riders; the grace window; `approxTimestampNoPlayersAboard` =
realtime), `NeedsPowerDown`/`PowerDown` (every sail `Raise(null)`, every engine `TurnOff`, each
wheel's `ResetSteering` — no wheel, no steering reset), `CurrentThrust` (anchored 0; `SailThrust`
and `EngineThrust` each a float sum), `EngineOn` (thrust, or the rudder past 0.02),
`EngineOnEligible` (`IsFlipped` unprobed: upright), `CalculateDesiredDrag` (no thrust 1.5, else
`DragByAngle.GetDrag` over the baked table — the bake is spherecasts against the hull: an input),
`BoatDecay` (→ `WaterVehicleDecay(60, timeSinceLastUsed, decayminutes ×2, decaystartdelayminutes)`),
`Sail.Lower`/`Raise` (Busy + Lowering/Raising, `timeUntilLoweredRaised`, the `OnFully…` invoke;
the thrust ramps over it), `SmallEngine.TurnOn`/`TurnOff`/`TryUseFuel` (quirk: a dry tank sets
`Reserved4`, then turns it off; the burn runs either way). `CalculateAdjustedMaxVelocity` passes
over truth's shore map (§ Shore drift; both vectors sit within 20 m of shore, so the shore
term clamps to 0.3: a weak check of the bilinear). `HandleBeachedPushing` is not ported. The tap builds the boat:
`rsf.bbsat <tag> <station> <prefab> <u> <v> <w> [yaw]` (a piece at build-area-local coordinates; a
block gets its own building), `rsf.call <station> FinishBuilding`, `rsf.tag pb PlayerBoat`;
`rsf.dumpboat` logs the boat's and its pieces' state. Server side: `deployable/boat_*.rs` (the station),
`small_engine.rs`, `anchor.rs`, `sail.rs`; `vehicle/player_boat*.rs` (`player_boat_damage.rs`: hits on its parts,
the wreck). Not ported there: `SmallEngine.TryUseFuel`, `PlayerBoat.OnAnchoredChanged`, cannons, a wreck's
sinking. Vectors: data/vector-probes/boat-*.toml on data/repro/accept-boats-1.txt. Lockstep start table: a loaded PlayerBoat's
`CheckForPlayersAboard` (2 s ± 0.2) and `BoatDecay` (60 ± 6), every loaded BaseBoat's
`CheckDriftToShore` (120 ± 12; the drift runs, § Shore drift).

## Shore drift (`shore_drift.rs`; `rsf-vehicle` `shore.rs`)

Truth `shore.<size>.<seed>.bin` (tools/truth `ShoreDump.cs`, per world: docs/truth/TRUTH-EXTRACTOR.md)
holds `TerrainTexturing`'s mainland/deep-sea `ShoreData`; `rsf_vehicle::shore` ports
`GetCoarseDistanceToShore`/`GetCoarseVectorToShore` (bilinear, the far edge's +1 tap dropped) and
`GetMap` (`DeepSeaBounds.Contains`). Without that file `world::shore_map` works the map out at boot
from the `.map`'s height, water and topology layers, as vanilla does at every start. The jobs are Burst
`FloatMode.Fast`, so `rsf_unity::distance_field` follows the AVX2 code of `lib_burst_generated.so`:
directions divide through `rcpps`, whose bits differ between CPU makes (in vanilla too), and a few
depend on the number of job workers. The dumps of 4000/7 and 4250/7 were made on a Ryzen 7 5800X
(AMD family 25, 15 workers); 1000/12345's and 2000/2026's logs are gone, their bits fit the same.
tests/shore_map.rs compares directions on that family only and prints `skipped` elsewhere, the rest
everywhere. `BaseBoat.CheckDriftToShore`: a fresh boat's `ServerInit` invoke (7200,
120 ± 12; a loaded one's is lockstep's start table, timer from the saved `shoreDriftTimerValue`);
the gates in vanilla's order (timer, `On`, mounted, parented, dead, `WaterFactor` < 0.1 over the
ocean at rest, `HasConnections` = a subscriber on the small-range group), then the coarse vector, the
`TraceAll` sphere sweep (radius `bounds.MaxExtent() + 2`, ours' physics, the boat's own colliders
and children skipped) and the move (colliders, group update, `SendNetworkUpdate_Position`).
Not ported: `DriftDelayed` and the kinematic check (PlayerBoat, Tugboat), Tugboat's players in its
`TriggerParent`, waves and water volumes in `WaterFactor`, the body's sleep.

## MLRS (`mlrs/`)

`MLRS` is a `BaseMountable` ridden on itself (no child seat). Prefab data comes from truth
entities.json (`truth::mlrs_fields`) and components.json `MLRSNodes` (`hRotator`, `vRotator`,
`firingPoint`: locals as `<field>.local`).
- **Ported:**
  - `PlayerServerInput` (±1 up/down and left/right).
  - `VehicleFixedUpdate` on the 1/16 s grid, newest first; not in a window replay off lockstep
    (`off_fixed_grid`: chance grid hits sent realign updates vanilla never sent). While broken it only syncs the
    `Reserved8` module flag, until 20 min pass and `SetRepaired`. Otherwise:
    - the storage state;
    - the target walked by the input, 75 m/s, while usable and mounted;
    - realignment while not firing. The first load snaps; later steps run `MoveTowardsAngle`.
      `Ballistics.GetAimToTarget`, then `TryGetPhysicsProjectileHitPos` over ours' physics.
  - `SetUserTargetHitPos`: clamped to the map, on the water or terrain surface, and pushed out of
    safe zones (truth `safezones.<size>.<seed>.json`, `world::safe_zones`).
    Gotcha: vanilla zeroes the true target's y once any safe zone exists.
  - `Fire` (`Reserved6`; `FireNextRocket` every 0.5 s). Each rocket is fired with
    `insideUnitCircle × radius mod` through `torpedo::try_fire_projectile_ent`, its gravity set
    to the aim's. `FireProjectile`'s launch offset is 0 here (not the default 1 m).
  - `EndFiring`: the aiming module loses 1 condition and, broken with max ≤ 5, is removed at the
    heartbeat; then `Broken`.
  - `AdminFixUp`.
  - `Save`/`Load` (`mlrs/save.rs`). A save's MLRSs init after the combat data (rocket
    projectile) is installed: `mlrs::init_restored` from `runtime::install_world_data`.
  - `OnChildAdded`: the storages' ids, linked every frame until spawned (`link_storages`), so a
    fresh MLRS saves them though no fixed step ran. `lastSent*` is taken when ours marks the entity dirty.
    Gotcha: every load restores the launcher settled on its target (as in a window's live save).
    A boot's `Load` re-aims at `TrueHitPos` instead; doing that in a replay makes the first step
    realign and send an update vanilla never sent.
- **Client RPCs** (`mlrs/rpc.rs`, guards from surface.json): `RPC_SetTargetHitPos` and
  `RPC_Fire_Rockets` for a player mounted on it, `RPC_Open_Rockets` / `RPC_Open_Dashboard` open
  the child storage. Not vanilla-checked (no capture fires one).
- **Not ported:** the rocket owner's kill credit, and the module item's `repairable` test.
- **World check:** data/scenarios/mlrs.txt (`task mlrs:world`; dumps add
  `m=User:True:hRot:vRot:gravity:ammo:realigning:next:radiusMod`).
  - Known diffs: `TrueHitPos` (≤ 16 ulps in x/z; up to 763 in y on seabed hits) and `HRotation`
    (≤ 5 ulps): terrain raycasts and the native transform's floats.
  - Flags, ammo, firing, gravity, the target and the rockets match on every line.
- Colliders: the bake takes the `DoorL` / `DoorR` (+ `…Slope`) boxes at the prefab's open
  pose, 1–2 m out from the cab (local x +2.48 and −3.58); vanilla's are shut, so bots walk past
  where ours collide. Fix belongs in the physics bake (animated door poses).

## Terrain (`rsf-vehicle` `terrain.rs`; server `engine/ground.rs`)

`VehicleTerrainHandler.FixedUpdate` for bikes, snowmobiles and modular cars: while not stationary,
every 0.25 s ± a `Random.Range(-0.025, 0.025)` draw (site `VehicleTerrainHandler.DoTerrainCheck`)
a ray 0.5 m up the vehicle's up and 1.5 m down it (mask 161546241) names the surface: terrain =
truth terrain.json's splat material at `GetSplatMaxIndex(point)` (tools/truth `WorldDataDump.Terrain`),
road names `rock`/`concrete`/`gravel`/`metal`/`path` → Road, `snow`/`sand`, `zero friction`;
no hit → ungrounded. A generated road mesh is `rock` (`GenerateRoadMeshes.RoadPhysicMaterial`).
Gap: another collider's PhysicMaterial name is not in the bake (Default), and `TreatSnowAsIce` tags are unknown. The snowmobile's `GetModifiedDrag` (on `CarPhysics`'
0.25 s drag refresh, body awake): off snow/sand/ice and grounded, `prevTerrainModDrag` moves to
`badTerrainDrag` (truth, 1.5) at 0.33/s; `InSlowMode` (`Reserved8`) once it gets there. The
damping it sets and `SetTempDrag` (hurt-trigger contacts) are physics.

## Trains (`rsf-vehicle` `train.rs`, `complete_train.rs`; server `engine/train.rs`)

The 1000 map has no surface rails, but its tunnel network does (the spawn population puts two
workcarts there at t≈64 s); the 2000 world is not needed. Ported (vector-checked,
data/vector-probes/trains.toml on data/scenarios/trains.txt): `TrainEngine.PlayerServerInput`
(throttle steps per press and per 0.55 s held, the `SetThrottle` / `SetTrackSelection` RPCs, the
horn `Reserved8`), `MeetsEngineRequirements` (a driver or a set throttle, and someone aboard:
mounted or in the platform's `TriggerParent`), `ServerFlagsChanged` (lights `Reserved5` and the
`CheckForHazards` InvokeRandomized with the engine; off clears `Reserved6`), `CheckForHazards`
(`HasValidHazardWithin` over `Lerp(40, 325, |speed| × 0.05)`), `PlayerDismounted` (horn off;
BaseVehicle's `ClearRecentDriver` invoke), `LightToggle`, `VehicleFixedUpdate` (BaseVehicle's
`Reserved7`, `CompleteTrain.UpdateTick` for one car — forces from pitch and throttle, damping,
the ±24 clamp, sleep after 10 s still —, the engine check, the burn `Lerp(idle, max, |throttle|)`,
the sync vars: `FuelAmountSync` / `NumConnectedCarsSync` queue a `PackedSyncVar` through
`WarmupSyncVars`, `LinedUpToUnloadSync` goes out at once as a `SyncVar` — `engine/train.rs`
`store_syncs`, `entity::sync_vars::send_now`; the three LE i32s are the saved `syncVars`). The server's trains, wagons included, are `engine/train_sets.rs`
(who is in which `CompleteTrain`), `train_tick.rs` (its tick) and `train_couple.rs` (couplings, `RPC_WantsUncouple`),
kept in `TrainTracks.live`; a pinned car takes its speed from the recording (`Env::pinned_track_speed`).
Not ported: trains and bodies hitting each other, collision damage, the coaling tower, hazard spline
walks (pinned `Reserved6`). World check: `task trains:world` (`rsf.spawnat` puts a workcart and its driver on
the tunnel track; dumps add `t=throttle:holdTime:trackSpeed:selection:fuel:cars:linedUp`).

Spawn (`engine/train_car.rs`, `engine/train_track.rs`; truth `trains.<size>.<seed>.json` from tools/truth
TrainDump, `RSF_TRAINS_JSON` overrides): `TrainCar.ServerInit`'s invokes and `Random.Range(20,
40)` draw, then `TrainCar.Spawn`'s snap — the front bogie onto the nearest spline point
(`TryFindTrackNear`, 15 m; the WorldSplineData LUT lerp, `GetDistance`), the rear
`distFrontToBackWheel` back along the track (`MoveAlongSpline` across connections, default
selection), the car between them; a rear at the end of the line walks the front back up from
it (`rearAtEndOfLine`). The bogie yaws (`Vector3.SignedAngle` of the wheel tangents) and the
item storage child go into a spawned car's `baseTrain` (`train_car::base_train`; `time` stamped
per send). A spawn group's vehicle gets its ServerInit children
(`children::spawns_own` → `spawn_for`: the workcart's fuel and item storage, driver seat). Gotcha:
`TryFindTrackNear`'s candidates are vanilla's Terrain-layer colliders in the sphere; ours tries
every spline. A fresh car whose `WorldSpaceBounds` hold a Vehicle World collider not its own dies
(`SpaceIsClear`, `space_is_clear`; the snap moves the car's colliders first; tests/train_space.rs
checks its 14 baked Vehicle World parts and a second car on the spot); a car with no track within
15 m dies too (`killofftracktrains`, loading included). A fresh `TrainCarUnloadable` is filled from
traincars.json (`wagon_loot.rs`); its crates' locks aren't.

Overground sidings (rails of hierarchy 2, `TrainTracks::sidings`; maps from 4250 on have them) are filled by
`ConvarControlledSpawnPopulationRail` (`spawn/siding_pop.rs`, its world side `populate/sidings.rs`): the density fill puts
an engine on the first siding without one and wagons on random ones, 75 m off both ends, then every siding still without an
engine gets one. Wagons weigh `traincar.wagons_per_engine` times.

Tracks without that dump (`engine/tracks_of_map.rs`): each map prefab's from trainprefabs.json at the map's records,
and the map's "Rail" paths raised 0.41 m, each with its own curve (`track_curve.rs`, `dataIndex` -1). `track_join.rs`
then cuts a rail where another track leaves it and links ends within 0.1 m and 10° (`CollateTrainTracks`).
tests/train_map.rs compares whole maps with vanilla's dumps by bits.

## Module conditionals (car modules' colliders; `entity/child_colliders.rs`, `vehicle/conditionals/`)

A module's colliders are compound shapes of its car's Rigidbody: ours places them at the module's
world pose and moves them with the car. `RefreshConditionals` (module add, `SetUpModule`,
`OnHealthChanged`) switches parts off (bumpers, wheel covers, panels); parts match truth
`vehiclemodules.json` (tools/truth VehicleModuleDump, `RSF_VEHICLEMODULES_JSON` overrides) by
module-space centre. Without that file modules have no colliders. Dumps since 2026-11-25 hold every
`module_entities` prefab (a module no car preset spawns, 2module_fuel_tank, from a lone spawn); older
ones miss the fuel tank, whose conditionals then never refresh. Checks:
`conditionals_match_vanilla`, `conditional_colliders_match_parts`. Their layer-15 `Main_WorldCOL`
boxes reach spawn bounds checks (`populate::validate::bounds_check`, whose box is half the bounds:
probed with tools/tap `rsf.overlapbox` / `rsf.dumpcolliders`).

## Vehicle vendor (`npc/talking/`, `vehicle/spawner/`, `entity/broadcast.rs`)

boat_shopkeeper on 1000/12345; no airwolf on our map. Data: truth
`conversations.json` (tools/truth ConversationDump; SerializeReference arrays tagged `$type`, Guid read
from `<Guid>k__BackingField`; `rsf-assets-scan --conversations` adds the mission-list, mission-completed and
sell-animals nodes' targets) and `vehiclespawners.json`; without them `provider::conversation_for` is None.
Checks: vehicles-vendor/-vendor2 vectors (tap `rsf.talk`), `task vendor:world`.

- RPCs (MaxDistance 3): `Server_BeginTalking` 2112414875 and `Server_EndTalking` 1597539152 (1/s),
  `Server_ResponsePressed` 2713250658 (5/s; body Int32 node, Int32 response, UInt32 previewed mission,
  UInt32 mission picked from a list, EntityID of an animal to sell: not ported).
  `Server_RewardChoiceSelected` 458746537 (1/s; body UInt32 mission, Int32 choice).
- BeginTalking: CanTalkTo → CleanupConversingPlayers → conversation (vendor: conversations[0]) →
  `SetActiveTalkingToNpc` → `UpdateFlags` (Reserved1 = IsPadOccupied) → first speech node + per-response
  PassesConditions → `Client_StartConversation`. ResponsePressed: conditions re-run `UpdateFlags` first;
  pass → `OnConversationAction` + resultingSpeechNode, else the failed node; node −1 → `Client_EndConversation`,
  else `Client_ForceSpeechNode`.
- `OnConversationAction`: other talkers get ActionEventOtherPlayerInvoked; scrap is summed over stacks,
  too poor → ActionEventPlayerTooPoor (two ForceSpeechNodes) and stop, else `UseItem` each stack in order
  (not Take); then `BroadcastEntityMessage` (Vis mask 1218652417) to the spawner.
- `VehicleSpawner.SpawnVehicle`: CleanupArea (layer 32768 IVehicleSpawnUser, a Boats spawner keeps helis;
  ServerGib) → NudgePlayersInRadius (`ForcePositionTo`; not NPC/mounted/disconnected) → spawn at
  spawnOffset → SetupOwner(safeRadius) → starting fuel (floor(capacity × 0.2); rowboat 50, PlayerHelicopter
  100, submarine 50, balloon 75) → flares.
- Linking: vendor ServerInit takes the nearest spawner within 40 m that spawns one of its messages;
  spawner ServerInit finds its RepairableVehiclePad and links vendors unless loading. IsPadOccupied = an
  occupant not IsDespawnEligable (spawnTime + 300 s). Conditions used: HasHealth(1), HasScrap(2),
  ProviderBusy(3), ConVar(7, `vendor_*_enabled`), VehiclePadRepaired(26); `inverse` applies after the switch.
- Not ported: HorseSpawner, RepairableVehiclePad, NPCShopKeeper greeting, missions.
