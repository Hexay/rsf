# Vehicles and siege weapons (`crates/rsf-server/src/vehicle/`)

`BaseVehicle` / `BaseMountable` without rigidbody physics. Saved vehicles (and their seats,
storages, modules) are restored from the `.sav` (`vehicle::restorable`: every `BaseVehicle` but
`RidableHorse`, whose AI is not run); `baseVehicle` (mount point list) is disk-only
(`saved::network_form` drops it, `persist::disk::DiskOnly` keeps it). Prefab data: entities.json
(`truth::vehicle`: mount points, `*StoragePrefab`, `*Effect` paths, a helicopter's explosion and
fireball, `allowSleeperMounting`, `reloadTime`, `timeBetweenFire`, the crane's `OnTriggers`) and
components.json (`truth::vehicle_parts`, from tools/truth `VehicleDump`: each mountable's
`mountAnchor` / `dismountPositions` and every `TriggerHurtNotChild` box, in prefab space).
A child's world pose (`entity::bounds::world_frame`, used by `WorldSpaceBounds` and the seat
anchors) goes through its parent: a restored child's `Transform` is local, a spawned template
child (`Parented`, docs/server/CHILDREN.md) keeps its local pose in the component — so fresh
vehicles' seats and storages count as theirs (`children::parent_of`).

Parts:
- VEHICLES-BOUNDARY.md — ported vs pinned in replays, § TriggerHurtNotChild (front/rear triggers),
  spawn-time items, spawned vehicles' save, car/balloon/bike/heli/boat/siege decay.
- VEHICLES-ENGINES.md — engines and fuel: model, server, § Fixed steps, § Boats and balloons,
  submarines, heli collision damage, pedal bike/DPV/tugboat, attack heli, kayak, hot air balloon.
- VEHICLES-FAMILIES.md — horses, player boats, shore drift, MLRS, terrain, trains, module
  conditionals, vehicle vendor.
- VEHICLES-SIEGE.md — siege guns (BallistaGun family), siege engines (catapult, ram, explosives).
- Patrol heli: HELI.md; Bradley: BRADLEY.md; turrets: TURRETS.md; player parenting: PARENTING.md;
  child entities: CHILDREN.md.

## Boundary

VEHICLES-BOUNDARY.md § Boundary.

## Collisions

`OnCollisionEnter` sees the speed left after the hit (`player_boat_collision`'s minimum velocity): Unity's rule, not proven by a recording.

## Siege guns

VEHICLES-SIEGE.md § Siege guns (BallistaGun family).

## Siege engines

VEHICLES-SIEGE.md § Siege engines.

## Engines and fuel

VEHICLES-ENGINES.md (also its § Fixed steps, § Boats and balloons).

## Horses

VEHICLES-FAMILIES.md § Horses (and § Horse decay).

## Player boats

VEHICLES-FAMILIES.md § Player boats.

## Shore drift

VEHICLES-FAMILIES.md § Shore drift.

## MLRS

VEHICLES-FAMILIES.md § MLRS.

## Trains

VEHICLES-FAMILIES.md § Trains.

## Module conditionals

VEHICLES-FAMILIES.md § Module conditionals.

## Car lift

`deployable/car_lift/` (rules: `rsf_io::garage`; the car's side: `vehicle/modular_car/lift_hold.rs`), geometry and
clip from truth `carlift.json` (without it a lift has no occupant). The RPCs, looting and the chassis destroy are
not ported. Recorded by `data/scenarios/car-lift.txt` with `RSF_TAP_LIFT=1`:

- A fixed step runs the cars' VehicleFixedUpdate, the lifts' FixedUpdate, then physics and the trigger callbacks: a
  car entering the zone in one step is grabbed in the next.
- `vehicleLiftAnim` advances once per frame between Update and LateUpdate by `Time.deltaTime`; a move starts in
  LateUpdate (an invoke). It still plays in the frame it reaches its end and stops in the next, `time` rewound, the
  joints left at the end. A reversal keeps `time`.
- `downPos` is zero on every instance, so MoveLiftDown on a stopped lift starts from the top, also at spawn and load.
- Setting the car kinematic, or back, makes its colliders leave and re-enter the zone in the same physics step.
- Without power a complete car stays held where it is, no longer snapped; an incomplete one is held and lifted anyway.

## Vehicle vendor

VEHICLES-FAMILIES.md § Vehicle vendor.

## ForcePositionToParentOffset in hunt-7

Vanilla's AntiHack correction for every player (parent uid 0 in all of hunt-7), not TriggerParent:
`UpdatePositionFromTick` (stalled / too far → `ResetTimer`), `ServerFinalizePlayers` (an Invalid
position), `DismountPlayer` while parented, `RPC_StartClimb`. Ours' extras are cascades (the replayed
client never follows our force); their first rejection is a siege-weapon/horse dismount (20 of 69:
NoClip on the mortar's layer-0 collider or SpeedHack right after `RPC_WantsDismount`, though the
dismount pauses are ported) or a parked vehicle's layer-13 collider (14). Vanilla-only ones: NoClip
against a parked motorbike (layer 27) ours never flags, `teleportpos` ours didn't apply, dismounts
into terrain. The dismount NoClips (hunt-11: 19 in 15 windows, every seat type) were the client's
last mounted tick, sent before it saw the dismount: vanilla's finalized `modelState.mounted` is
`isMounted` (`UpdateModelState` in `CheckModelState`), so `UpdatePositionFromTick` drops it; ours
sets that bit at finalize (`entity::antihack`). Ours does not clear a
client's own mounted bit there as vanilla does: a replay runs a frame between two ticks vanilla
receives in one, so a fuzz tick's junk flags (FLYING|MOUNTED…) would become ours' finalized state
and start `ShouldIgnore`'s 2 s admin-cheat window where vanilla's next tick overwrote them.

## Dismount points (`dismount_pos.rs`)

`GetDismountPosition`: a vehicle's mount point (`IsVehicleMountPoint`, by prefab) defers to the
vehicle unless `childMountableHandleDismountPoints`, a vehicle to its vehicle parent; `dismountStyle == Closest` sorts its points by squared
distance to the rider's `TriggerPoint` (its position as `mount::sync` last placed it), else prefab order. `ValidDismountPosition`, in order: clearance capsule (point +0.5 to
+1.3 m, r 0.5, mask 1537286401), `IsVisibleAndCanSee(point + up·0.5)`, then unless
`legacyDismount` `AntiHack.TestNoClipping` from `GetDismountCheckStart` (anchor + noclip offset,
Chair 0.32 back / 0.25 up, SitGeneric 0.26 / 0.25; `noclip_margin_dismount`, the mountable
ignored, vehicle layers skipped: `rsf_antihack::dismount`). Zipline, parachute and ragdoll ignore
their own colliders; the biofuel stir mount skips visibility and ignores its parent. No valid point,
or one over 10 m: `DismountPlayer`'s kill branch; `AttemptMount` refuses a seat without one
(`HasValidDismountPosition`); a pool table falls back to its anchor. A gun's points hang under its
aimed node chain (truth `BallistaNodes.transforms.dismountPositions`; the mortar's under
`mortarBaseRot`). A `MotorRowboat` at ≤ 4 m/s (its track's velocity) tries its valid
`stationaryDismounts` first, nearest the rider. Truth dumps before 2026-11-08 lack both: re-run
`task truth`. Not ported: `PlayerBoat`'s building-block check start.

A replayed dismount takes ours when it is within 5 cm of the recorded point, else vanilla's, logged
as `DismountPlayer: dismount point ours …, vanilla … — <prefab>: <point> <verdict>; …`. The pin is
kept for:
- A boat with `Closest` (RHIB): its seats sync by `MountSyncType.Parent` (the rider parented to the
  seat), which ours does not port; the rider's position, and so the sort, differ.
- A vine (s35, s40): vanilla takes a later point than the first one ours finds clear (the tree's
  colliders are not in the bake).

## Collision damage (`ground_damage.rs`, `car_damage.rs`)

Live and in det runs a GroundVehicle queues its own: each touch the PhysX step reports for its body or a bike's sidecar
(`item_physics/physx/ground_collision.rs`, `ProcessCollision`) and each occupant its hurt triggers hit
(`OnHurtTriggerOccupant`: the push back, the drag for a second). Its next tick that is due, at most every 0.33 s, deals
them (`ground_damage::deal` → `collision_damage.rs`). Without `rsf.physx` (for all but modular cars `rsf.physx.rides`
too) a vehicle has no body, so nothing is queued. A crane nobody attacked for 600 s heals itself in the same tick, as vanilla's.
`RUST_LOG=rsf_server::item_physics::physx::ground_collision=debug,rsf_server::vehicle::collision_damage=debug` logs both halves.

A pinned replay takes the amounts from vanilla instead: ClockTap records
each `DoCollisionDamage` (clock `car_damage`: vehicle, hitEntity, damage), RandTap the draws of
`EngineStorage.OnModuleDamaged` / `ModularCar.PropagateDamageToModules`. From there both are the same:
module split and propagation, module Hurt, engine-part wear (hunt-16: the v8 engine parts' condition
in 7 windows). Captures before 2026-11-11 have no records: those parts stay as loaded. An attack on
a car's module (`melee::on_attacked` → `car_damage::on_attacked`) takes the same module chain; a
module never dies (its `Die` is empty) and the car dies once every module is at 0
(`ModuleReachedZeroHealth`; `OnDied`'s dismounts and lock removal not ported). A bike's riders
take `Bike.DoCollisionDamage`'s share past `playerDamageThreshold` (driver `(d − t) / 2`,
passengers half, 9999 past `playerDeathThreshold`); one hurt by more than `bike.playerdamageragdolltheshold`
is thrown off, without `GetMountRagdollVelocity`.

Helicopters: `ProcessCollision`'s pending sum is pinned (clock `heli_damage`), `DelayedImpactDamage`
and `OnDied` are ported (`heli_damage.rs`, `death.rs`; VEHICLES-ENGINES.md § Helicopter collision
damage). CH47 at the origin (`data/repro/ch47-origin.txt`, bigmap; probe capture
out/botfarm/veh27/r1) hits a `wall_300_pillar` at 27.6 m/s (pending 0.897, 4000 → 412 HP), a
second impact 4 s later kills it.
`OnDied`'s `ServerGib.CreateGibs` (`death::create_gibs`): pieces from truth ch47.json `gibs`
(7, CH47 only); ours spawns 7 `servergibs_ch47` then the 12 fireballs, as vanilla; the replay
pairs neither (fresh ids). Their rest poses need `--features physx`.

## World check (`task vehicles:world`)

`tests/vehicle_world.rs` replays vanilla's det run of data/scenarios/vehicles.txt on ours (the
event_world harness: det clock, draw census, invoke order) and diffs each `rsf.dumpveh` line per
tag (`[rsf-tap] veh`: flags, fuel, pending fuel, next check, cached HasFuel, throttle, brake,
health, driver, speed, steer, engines / `h=` heli input). `GetSpeed` is pinned from vanilla's
dumps. The scenario commands (`rsf.input`, `rsf.fuel`, `rsf.dumpveh`, `rsf.give` into an engine
slot, `AttemptMount` via `GetIdealMountPointFor`, `EnsureDismounted`, `RPC_Open|CloseGunnerView`;
`rsf.input <p> <buttons> [mouseDx] [pitch,yaw]` sets the aim angles) are in `engine/scenario.rs`;
the attack heli's dump appends ` g=GunState:clip:inventory:…` (compared up to inventory). Capture: the command in the scenario header (`OUT=out/vectors/vehicles`, the
test's default; `RSF_VEH_WORLD` points elsewhere). The harness runs lockstep's start invokes
(`start::start_invokes`: the oil rig's puzzle reset spawns three BoatAI RHIBs at f128, the first
HasFuel drawers), restores the save's balloon, puts the heartbeat on whole start seconds, and
replays vanilla's collision damage (rand.jsonl `car_damage`) as `rsf.collide <tag+offset> …`
steps, and its helicopter impacts (`heli_damage`) as `rsf.heli_impact` a frame later
(`DelayedImpactDamage` is an `Invoke`: LateUpdate, after that frame's dump). Each tag's first
dumped flags are pinned back to its spawn's second step (the body's state before the first dump
is physics: h1 sleeps, so no wheel flags). The census keys `DoTick` jitter draws by vanilla's net
ids; `census::VanillaIds` maps a tag to vanilla's id (`event_world::run_scenario` fills it from
the log's tagged spawns and `rsf.tag` replies for every scenario world check; an untagged child of a
tagged spawn takes vanilla's id at the same offset, e.g. the attack heli's turret). The capture
needs `RSF_DET_INVOKES`; the check needs truth terrain.json. Ported for it: BaseVehicle's
`Reserved7` scope for every family, engine on or off (`rsf-vehicle`
`base.rs`); the heli's `SleepWheels`/`TryWakeWheels` (no wheel flag while stationary),
`IsGrounded`'s `cacheGrounded` while stationary and its one-step contact delay after a wake;
`lastEngineOnTime` = `realtimeSinceStartup` at `ServerInit`, restamped on every flag change while
off; the heli's `UpdateNetwork` as a lockstep invoke; the terrain check and the snowmobile's slow
mode (VEHICLES-FAMILIES.md § Terrain). Known diffs, physics only:
- h2 (engines, flags, f2801–3139): h2 spawns 25 m up and falls, landing at f2913; no body,
  so its wheels rest from the spawn (flags and a `lastEngineOnTime` stamp at f2800, vanilla's at
  the landing). Exact needs the rigid body (gravity, PhysX `WheelCollider` contact:
  research/physx-stage14-vehicles.md) or pinned per-wheel `isGrounded`.
- h1 roll/pitch f66–69: vanilla's resting body is tilted (`Dot(up, right)`/`Dot(up,
  forward)` ≠ 0 in `SetDefaultInputState`); ours sits level. Needs the body's resting pose.

`task vehicles2:world`: pedal bike, tugboat, DPV (out/vectors/vehicles2).

Invoke order: vanilla runs `Invoke` one-shots in
`InvokeHandler.LateUpdate`, after the Update-phase scenario step and dump, so
`FinishStartingEngine` runs in a late phase (every `entity::invoke` kind: `schedule::invokes::run_late_invokes`,
before `invoke_handler::late_update`); `CheckInvalidBoat` / `BoatActualDeath` too (both are
`Invoke`s, and `InvokeHandlerBase.LateUpdate` is `DoTick`'s only caller). `ServerMgr.DoHeartbeat`
(an `InvokeRepeating`: DoRemoves) runs after FixedUpdate, before `ServerMgr.Update`
(`item::removes::heartbeat_slot` in Inbound after the invokes, in every run; its timer is
`sim::heartbeat`).

Boats: data/scenarios/boats.txt (flat sea via `weather.ocean_scale 0`, a rowboat and a RHIB
spawned at the surface off the south beach, driven, toggled, left to drift and cut out; dumps
add `b=steering:gasPedal:lastHadDriverTime:targetGasPedal`; `Reserved7`/`Reserved9` pinned from
the next dump), `task boats:world`.

Submarine: data/scenarios/submarine.txt (a solo sub over ~23 m of flat sea: a start without fuel,
fuelled, started, a dive into the seabed, surfacing, reverse, the driver leaves, two torpedo
launches, a failed press, the light toggled twice); dumps add
`s=_throttle:_upDown:_rudder:_oxygen:curSubDepthY:timeSinceLastUsed`; depth and `Reserved7` pinned
from the next dump, its collision damage (health drops) replayed as `rsf.collide sb sb`.
`task sub:world`. Trains: `task trains:world` (VEHICLES-FAMILIES.md § Trains).

Physics boundary of these worlds (kept pinned): WheelCollider / `CarPhysics` drive forces, rigid bodies, buoyancy,
`ProcessCollision` impulses, `GetSpeed` (the pinned track's velocity on forward). Porting the
PhysX vehicle SDK: research/physx-stage14-vehicles.md.

## Not ported (and why)

- Restored modular cars' boot settle, world checks only: npcw1's bare chassis 2568 tips from the
  save's 45.9° to 60.9° pitch and stops at frame 470 (`NetworkPositionTick @x,y,z` in
  det-invokes): CarPhysics + WheelCollider rigid-body motion that ours cannot seed (vehicles are
  not PhysX bodies even under `+rsf.physx 1`: PHYSX.md § Not done). `task npc:world` pins it
  (`tests/npc_world.rs` `rest_pins`): det-end.sav's pose (position + rotation, `rsf.pose
  <file>~ x y z rx ry rz`) at the last frame the car moved. A pin, not a port.
- Deep-sea RHIBs (`rhib.deepsea`): their `rhibaidriver` child is a `BoatAI`, ported in
  `spawn_group/boat_ai/` (OnTick on `BoatWorkQueue` the frame after the invoke, the states,
  context steering, avoidance feelers, think/pursuit, group coordination, RemoveAI). Its steering
  and gas reach the engine, but the hull is a rigid body with buoyancy, so ours never moves (the
  stuck timer reverses ours where vanilla drives on). `task npc:world` pins vanilla's hull
  poses instead (`tests/npc_world.rs` `boat_pins`: each frame's `AIDriverUpdateLoop … @x,y,z`
  from npcw1's det-invokes as `rsf.pose rhib.deepsea.prefab~ …`, the nearest hull; yaw = heading
  over ±8 frames; `RSF_NPC_BOAT_PINS=0` runs without): a pin of physics ours cannot seed (ocean
  simulation, buoyancy, PhysX), not a port. Hull setup order: vanilla runs the three
  `SetupInternal`s (`Invoke` of a `SetupAI` closure, InvokeLog `<>c__DisplayClass159_0.<SetupAI>b__0`)
  in hull order 1, 3, 2: its `curList` swap-removes. Ours' list is not vanilla's, so the census
  `InvokeOrder` orders them (`census::ported_name` maps the closure to `BoatAI.SetupInternal`,
  keyed by the BoatAI's net id). That needs vanilla's net ids: `npc_world` continues ours' ids
  after the det run's start uid (`start::pin_start_uid`) and runs the start list as
  `start::install` does (`install_start_invokes`: the loaded NPC vending machines' install was
  running twice, an extra fishing rod + paddle), and an NPC loadout's `playerOnlyEntity` item
  (MedicalTool) creates its held entity (`held_parent::on_given_to_player`). Their (and their
  children's) pose, network group and steering flags are allow-listed by root in
  `data/statediff-allow.toml`; the DeepSea
  event's own spawns (`smallboatpassenger <missing>` in a window that opens it) are not. Not
  ported: `NightCheck`, the sync vars (`GroupId`, `BoatID`, `LoadMode`), `BoatAttacked` /
  `BoatDied` / `OnDismountAll`, the scientists' think mode and mounted-weapon targets,
  `DeepSeaManager.RegisterRHIBs`, `HasCloseConnections`' group subscribers.
- Deaths of non-helicopter vehicles: no data in batch-2/3 captures (every one was an admin
  `entid kill`). Siege engines: VEHICLES-SIEGE.md § Siege engines.
- Ziplines (`vehicle/zipline.rs`): a launch point on a power line or floating city 4 finds its target itself
  (`zipline/targets.rs`: the prefabs' targets placed by the .map, so on any map), `MountPlayer` hangs the rider on a
  `ZiplineMountable`, `zipline/ride.rs` moves it. A loaded save keeps its targets.
- Vine swings (`vehicle/vine.rs`; launch points from truth `vines.json`, state in `net_cached::Caches`):
  `RefreshVineState` hangs the vines, `SV_Swing`/`ProcessMovement`/`OnArrived` carry a rider over, USE past
  halfway changes vine, a felled tree takes its vines along (`vine/trees.rs`, `vine/swing.rs`). Compare a
  vanilla swing under `+rsf.framegrid 1`: a pose turns with every frame's step. A sent position is then vanilla's of that
  frame to the bit, before or after the frame's `ProcessMovement`: vanilla's `InvokeHandler` fills a finished invoke's
  slot with its last one, so the position tick changes sides with invokes ours doesn't have; ours always sends after.
  TODO(exact): a vine sends its resting pose once less than vanilla after an arrival. `vine/ride.rs`: the distance
  stat; `vine/stump.rs`: the stump a tree leaves and the tree that grows from it.
  A `spawn`ed vine is never `Initialise`d (every vine the bigmap bots touch: `vineMountable`
  origin/destinations empty). There `SV_Descend` (IsVisible 3, unmounted vine) faces
  the vine along the flat body forward, starts its position tick, mounts without checks (the
  `mounts` pin's position) and sets `On` + `Reserved2`; `SV_Swing` finds no destination (a short
  read kicks). While `On` (`OnFlagsChanged`, also from the save) `ProcessMovement` runs every
  frame: `Reserved3` off, `DismountAllPlayers` — `On` never clears, so a rider is put off in
  the frame of any mount, after its RPCs and before its updates go out (vanilla's probes: `DismountPlayer` 3–4 ms after each `MountPlayer`).
- Restrained players' seat moves (`RPC_ReqForceMountNearest` / `RPC_ReqForceSwapSeat`); seat swaps
  themselves (`vehicle.swapseats` / `swaptoseat`) are ported (`vehicle/seats/swap.rs`; car code
  locks: `vehicle/modular_car/lock.rs`, a loaded car's `lockCode`/whitelist, also in
  `MountEligable` and module looting; `TryAddALock` not ported), but for `IsSafe` (vendor safe areas), server
  gibs, `CL_MountingBlocked`, rivers and lakes in the DPV depth.
- A scrap heli's loot `IsVisible` refusals: vanilla refuses every one in batch-3, ours pass. The
  bots stand inside the cabin hull (heli 7504, local x within its ±1.26 m side walls, eyes 1.4 m
  up), where vanilla's eye line or rays meet a hull collider ours' do not (a ray starting inside
  one of ours misses it). Unresolved.
- A fresh helicopter's spawn fall: no client sees it before it lands (hunt-10 s27: first sighting
  1.5 s after the spawn), so `track::Pending` holds it at its first recorded pose with the kill
  triggers armed; vanilla's two kills there happened mid-fall, tilted (the box misses the player by
  ~2 cm at both recorded poses). Live (unpinned) helicopters have no rigid body, so never arm them.
- MLRS colliders (doors baked open): VEHICLES-FAMILIES.md § MLRS.
