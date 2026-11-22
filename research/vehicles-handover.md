# Vehicles port handover (system 8 of research/porting-plan.md)

Worktree /srv/agents/work/rf-port-vehicles (branch fix-port-vehicles, breadth pass). Goal: identical to vanilla
26139947, world state included; real ports only. Facts: docs/server/VEHICLES.md (§ Horses, § Engines and fuel,
§ Player boats, § Shore drift, § MLRS, § Trains, § Siege engines, § Vehicle vendor, § World check, § Not ported).
Per-pass history (fix-vehicles17 … fix-vehicles62): `git log -p -- research/vehicles-handover.md`.

## Start here

- Breadth pass (FIX-AGENT-BRIEF § Breadth pass) done on fix-port-vehicles: vehicles queue 281 → 100 unported;
  ~313 methods ported unwired into crates/rsf-vehicle. Owner `vehicles` left: 2 (below). The rest is owner `-`
  (Env leaves, not ports), electricity, ai.
- Extension (census methods with no system on vehicle types): seeded per candidate with `task port:queue --
  <Type.Method> --ready`; ported into boat_ai(_states), boat_tick, car_tick, ground_parts, ground_tick,
  horse_body, vehicle_base, vehicle_children, train_collide (+ dpv, train, car_save). Done: only the
  construction-only methods below stay ready. BoatAI's think/avoid/states stay in rsf-server and are `BoatAiEnv` leaves.
- Breadth layout: one module per family, each with an `XEnv` sub-trait of `env::Env` for the engine's answers
  (`entity::EntityEnv` ← `mountable::MountEnv` ← `ground::GroundEnv` / `mount_points::SeatEnv`;
  `inventory::InventoryEnv` ← `modular::ModularEnv` ← `module_storage::StorageEnv` ←
  `modular_inventory::ModularItemEnv` ← `car_save::CarEnv` (+GroundEnv); `horse_parts::HorseEnv`;
  `train_car::TrainCarEnv` ← `train_set::TrainSetEnv`; `marine`, `crane`, `games`, `stats`, `mlrs`, `world`).
  ~190 leaf methods; none implemented by rsf-server yet.
- Exact pass (wiring): implement the sub-traits in rsf-server and switch its inline code over to these ports;
  each has a port in rsf-server already for e.g. ModularCarCodeLock.CheckEnableCentralLocking, horse inventory,
  TrainTrackSpline walk. Dual implementations to retire: `BaseEntity.IsOutside()` (rsf-server
  privilege/outside.rs:15 tags it without the `()` hint, so it never resolved).
- `TODO(exact)` (15): TimeSince.PassedSince not in the decompile (`marine::boat_save`); null CreateEntity / null
  GetContainer throw in vanilla (`module_storage::create_storage_entity`); culture ToLower
  (`stats::lookup_name_lower`); HashSet<ITrainTrackUser> order (`train_car::register_track_user`); null
  `child as StorageContainer` throws (`vehicle_children::dpv_on_child_added`); 10 Unity built-ins routed
  through `EntityEnv` (`v_*`/`q_*`): implement each with rsf_server::math::unity (ProjectOnPlane has none yet).
  Never hand-write Unity Vector3/Quaternion math in rsf-vehicle (math.rs header).
- Not ported (construction only, no server-observable logic): `GetWheels` (Bike, ModularCar), `PreInitShared`
  (Bike, RidableHorse), `GroundVehicle.CreateFuelSystem`, `HotAirBalloon.InitShared`, `BoatAI.SetupStateCache`,
  `BaseVehicle.Enumerator.Box.Enter/LeavePool`, `BaseVehicle.add_*` event accessors.
- Work comes from `task port:queue -- vehicles --ready` (callees first); ai, vehicles and electricity go first.
- Divergence hunting only for a regress entry that blocks the merge wave. Each fix branch starts from origin/master
  (never the previous fix branch); bigger branches, landed in batched merge waves. Progress: `porttags progress --merges`.
- Read docs/net/FIX-AGENT-BRIEF.md first. Method list: `task rsre -- packet vehicles` (regenerate
  out/packets/26139947/vehicles.md; it predates most ports).

## Tools

- World checks: `task vehicles:world`, `task horse:world`, `task mlrs:world`, `task vendor:world`, `task npc:world`.
- Vehicle regress entries: `data/regress/vehicles*.toml`, `decay-vehicles-s20.toml` (`vehicles-samdip2` 0/25).
- Vectors: `data/vectors/server/{vehicles-base,-eyes,-flares,-load,-owner,-vendor,-vendor2,-vendor3,vehicle-timers,
  train-signal,sam,sam-targets,sam-heal,horse-loot}`; probes `data/vector-probes/server/`; scenarios `data/scenarios/`.
- Det A/B template: scenario `data/scenarios/vehicle-timers.txt`, vanilla `out/veh61/vvt5` (tap-bin master 48396cc2),
  ours `out/veh61/vt62f` (`+rsf.save`); compare method/sender/due/order. Same shape as npc55's removal-timers A/B.
- `replay actions` (docs/net/replay/STREAMS.md § Actions), `replay spawndiff`, `replay randdiff`; `RSF_REPLAY_UNPIN_UPDATES=1` drops
  `vehicle_tracks.updates` to test ours' own UpdateClients clock.
- Taps: `tools/tap/src/VehicleSleepTap.cs` (sleep flips + `state:"scan"` rows), `SamClockTap.cs`, `FixedGridTap.cs`.
  SAM probes: `data/probes-sam.toml`, `out/veh61/probes-rocket.toml`.
- Repros (`task repro:up|run|down`): `data/repro/{sam-dip,sam-heli,drive,car-shove-player,hab-armor,ch47-origin}.txt`.
- Probe recipe (short det capture, own clone):
  `cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<x>`, then from
  the worktree `OUT=out/vectors/<sys> FRAMES=720 PORT=<free> SERVER_DIR=<clone> TAP_BIN=out/tap-bin/<name>
  RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-720 RSF_SCENARIO=$PWD/data/scenarios/<sys>.txt tools/locked.sh vanilla sh
  tools/determinism-run.sh` (background, ~2–3 min); delete the clone after. Vectors: `SYSTEM=<sys> … tools/locked.sh
  vanilla sh tools/vectors-run.sh` (same scenario, writes data/vectors/).

## Live queue

0. Breadth leftovers (owner `vehicles`): `BaseEntity.IsVisibleAndCanSee(Vector3,Single)` waits on electricity's
   `BaseEntity.CanSee`; `TrainTrackSpline.MoveAlongSpline(Single,Vector3,Single,TrackRequest,SplineAction)` is
   ported in rsf-server (vehicle/engine/train_track.rs:141 `move_along`) under a tag hint that doesn't resolve
   (`(prevSplineDist, …)`): fix the tag in the exact pass (touching it there needs vectors per porttags lint).
1. `task port:queue -- vehicles --ready`. Known unported callees from earlier passes (check the queue's order):
   - Flares: TryFireFlare / LaunchFlare / HeliPilotFlare (pilot FIRE_SECONDARY), FlareFireFailed, DoServerDestroy's
     DropItems, AdminFixUp's refill (`vehicle/engine/heli_flares.rs`).
   - PlayerHelicopter.Save pitch/roll/yaw: PilotInput / SetDefaultInputState (`vehicle/engine/heli_save.rs`, TODO).
   - Vendor: Greeting, buyEffect, victory gesture; HorseSpawner respawn; mission branches (`_activeMissionIndex`
     held -1); other NPCTalking providers (`provider::PORTED`); BroadcastEntityMessage's other receivers;
     NudgeTrigger membership (`spawner/area.rs` in_trigger is a point-in-OBB approximation).
   - Trains: SpaceIsClear kill, bogie yaws, `rearAtEndOfLine`, TryFindTrackNear's Terrain-layer candidates,
     couplings, UpdateClients/DecayTick bodies, ModularCarSeat code-lock swap gate.
   - Cars/mounts: ModularCar.DoDecayDamage, BaseModularVehicle.get_IsEditableNow (lift), BaseMountable.AttemptDismount
     / DoServerDestroy, TrainCar wheel positions, AttackHeliGunnerSeat/BasicCar EyePositionForPlayer overrides.
   - Push predicates: `swimmingState` hysteresis, OnLadder (TriggerLadder membership), IsBuildingBlockedByVehicle,
     PlayerBoat `Anchored`, Tugboat wave height (`vehicle/push_rules.rs`).
   - HotAirBalloon: raisedBounds/collapsedBounds swap (truth has both in entities.json), `Removed`'s DelayNextUpgrade.
   - Parachute collision death (`vehicle/parachute.rs`; follow on `distanceTravelled`). MLRS rocket owner kill credit.
   - Horse: moving items into the horse, protections, speed mod, the OnInventoryDirty caller; rest in VEHICLES.md
     § Horses "Not ported".
2. known.txt V4: HandleMountedOnLoad (a Parent seat rider's disk save lacks ParentInfo; vehicles-eyes/known.txt).
   It unblocks porting UpdateModelState's `ms.mounted = isMounted` in `save_player::update_model_state` (alone it
   fails 25 vectors: gf31-position-tick ×14, SamSite.WeaponTick ×11) and DismountAllPlayers vvt5 #7.
3. DismountAllPlayers vectors (vvt5 #6, #7). #6: PT boat mid-Kill (the probe writes no save/prefabID for a dying
   entity). #7: the `parentBone` field (`watch/entity.rs`) doesn't read a restored NPC held entity's parent from
   `Restored`; with that read #7 fails on the rider's flags (V4) and `dismount_pos` on a Broken boat (vanilla
   (-120.395, 0.264, -250.122), ours (-120.055, 0.400, -248.975)). That read also flips cap-cargo-crane#8503/#8516
   (HarborCraneContainerPickup.CheckMoveQueue) skip → fail, unexplained. Neither change is committed.
4. Other open V-codes (legend: `grep -rh 'Vehicles V' data/vectors/server/*/known.txt`):
   - V5 bench drops colliders (pad occupancy, vehicle broadcast: vec-vendor #63/#65 "buyboat" reaches no spawner;
     vanilla draws 3: MotorRowboat.ServerInit, DecayEntity.ServerInit ×2). Shared with research/npc-handover.md item 4.
   - V11/V12 TrainSignal: next signal and track users hang off TrainTrackSpline (MonoBehaviour, no net id; the only
     static list SidingSplines holds splines), so no static-list root reaches it.
   - V1 (module without its car), V2 (no body velocity), V3 (bone-hung seats, see item 7), V6–V10: bench/probe state.
5. SAM body sleep: wake half ported (`rsf_vehicle::body_sleep`, `deployable/sam/targets.rs` body_awake); sleep entry
   waits for S14e. Drone controlled/`isGrounded` (SweepTest of the flown body) also S14. No-rows fallback = Unknown
   (not a target). Det capture `data/scenarios/sam-heli.txt` → out/veh57/samheli2.
6. PhysX stage 14 vehicle sim: research/physx-stage14-vehicles.md § 4 (S14a–g). Oil-rig/deep-sea RHIBs stand still
   without S14f buoyancy + MotorRowboat thrust (BoatAI decision layer is ported); npc:world pins hull poses.
7. Bone poses for bone-hung seats (horse saddle, bike, craneoperator bone 3042214834): ours keeps the static frame.
   Retires V3, the skipped OverrideViewAngles (`rider_pose::face_anchor`) and the eye guard in
   `entity/bounds_eyes.rs` (`world_mounted_position`).
8. Boat building (scoped, not started): research/boat-building-scope.md. Then a PlayerBoat world check on
   `data/scenarios/playerboat.txt`, `HandleBeachedPushing` (PlayerBoat.cs:1197; needs a hull body), Kayak vectors
   (`Kind::Kayak`, no probes yet).
9. Live-server fixed grid: the engine's `fixed_update` and every `(time*16).fract()` gate (cargo, ch47, heli,
   bradley) hits k/16 only by chance off lockstep (free 240 fps clock). A step counter fixes the live server but moves
   every window replay's vehicle sends: plan it as its own change with a full regress A/B.

### Parked (hunt-era)

- samdip2 launch lag: `tube_launch` 15–30 ms late, growing per volley; 4 hits one fixed step late. Next would be
  WeaponTick dues + `lockOnTime` per volley both sides (DoTick reschedule tried, byte-identical, reverted).
- Per-reader pose stamps: negative result, patch out/veh47/poses-wip-p2.patch; don't retry without a target diff on master.
- carrepel (a) / carshove: vanilla car hurt from a debris/heli shove (GetSpeed spike); PhysX boundary, speed pin only.
- Horse fixed-update seat clips 175 vs 176 (horseupdate): CheckBox hit timing on the ridden pose.
- PT boat 50cal rider line of sight (phase-terrainslice-s1, out/botfarm/hunt-9/s1): vanilla's 3 rays from 23131's eye
  are blocked, ours' pass; likely a PT boat/turret collider bake miss. Check with a vanilla `rsf.call` raycast.
- event_world baselines: `patrolheli_matches_vanilla` needs `--features physx` + `RSF_PX_WORLDMODELS`;
  `bradley_crew` 67/733 is the BRADLEY.md NPC combat divergence.
- Catapult fireball rest positions ~0.5 m off (impact point a step from vanilla's).
- Boot-fill tunnel workcarts spawn at boot in ours vs ~64 s in vanilla: events line, not vehicles.

## Exact pass

Worktree /srv/agents/work/rf-exact-veh, branch fix-exact-veh (playbook docs/server/EXACT-PASS.md).
Logs and triage lists: out/exactveh/ (`unver0.tsv` = baseline covered-unverified tags with fn per
site, `reach0.tsv` = name-graph wiring guess; scripts in the session scratchpad: `unver.py`,
`reach.py`, `firsttag.py`).

- Baseline (master 44220b450): vehicles 391 called, 292 covered, 80 verified. Unverified 213: 187
  rsf-vehicle (148 unwired breadth `XEnv` ports), 38 rsf-server (#[hit], no entry reaches them),
  2 rsf-nav.
- Push 1 (pure refactor; tools/ab-bytes.sh on car2-damage, vehicles2-horseupdate,
  netvis-dismountkill, vehicles5-carshove: identical except coverage.json):
  - rsf-server: one #[hit] fn per vanilla override: Bike/ModularCar/RidableHorse(/Snowmobile/
    BaseSubmarine/BatteringRam).UpdateClients (`vehicle/update.rs`), BaseMountable.AttemptDismount
    (`dismount.rs`, with IsTransferring and AllowPlayerInstigatedDismount), BaseVehicle.UpdateMountFlags
    (`mount.rs`), BaseVehicleModule.Hurt vs VehicleModuleEngine.Hurt (`car_damage.rs`),
    ModularCar.MaxHealth vs BaseVehicleModule.MaxHealth (`combat/hurt.rs`), VehicleModuleStorage.Spawn
    (`spawned.rs`). Master's shared fns gave false hits (BatteringRam.UpdateClients for every kind,
    VehicleModuleEngine.Hurt for every module, BaseVehicleModule.MaxHealth for every prefab).
  - rsf-vehicle: `rsf_vectors::cover::hit` (fix-exact-small) on 11 wired ports: MotorRowboat/RHIB.EngineOn,
    CompleteTrain.ParamsTick, BaseHelicopter.HelicopterInputState.Reset, BaseBoat.WaterVehicleDecay
    (kayak gate), VehicleModuleEngine.GetPerformanceFraction, Bike.get_ThrottleInput (Bike kind only),
    TerrainTexturing.GetCoarseVectorToShore, VehicleTerrainHandler.GetOnRoad/FixedUpdate.
    `env::traced` deliberately records no coverage: many traced names are engine leaves, not ports.
- Blockers (open):
  - DiverPropulsionVehicle.SendClientUpdate: no entry or vector reaches a DPV update; left as a
    secondary tag on `update.rs` `pack_neutral_inputs`.
  - rsf-server tags no regress entry reaches (need server vectors from a scenario that spawns them):
    BaseBoat.ServerInit/CheckDriftToShore/WaterVehicleDecay, MotorRowboat.BoatDecay, Kayak.ServerInit/
    BoatDecay, TrainCar.Spawn/SetTheRestFromFrontWheelData/SpaceIsClear, TrainTrackSpline.GetPositionAndTangent/
    MoveAlongSpline, WorldSplineData.GetPointCubicHermite, ModularCar.ModuleReachedZeroHealth,
    BaseVehicle.GetIdealMountPointFor/CheckNavmeshSettled/RebuildTile, PlayerEyes.set_bodyRotation.
  - fix-capture (2026-11-21): scenarios `veh-boats.txt` / `veh-trains.txt`, probes `server/veh-{boats,trains}.toml`.
    Verified: BaseVehicle.GetIdealMountPointFor (2/0/0), WorldSplineData.GetPointCubicHermite (24/0/0),
    TrainCar.SpaceIsClear (1 pass + 1 known: the overlapped car is no node). Captured, not stored (they only skip;
    raw in out/capture/{boats,trains}-vec): BaseBoat.ServerInit/CheckDriftToShore (`lastDriftCheckStatus`,
    `inCinematic` not settable), Kayak.BoatDecay (`timeSinceLastUsed`), Kayak.ServerInit (`inCinematic`),
    BaseBoat.WaterVehicleDecay (static: ours' signature is the post-gate part, no `entity` arg), MotorRowboat.BoatDecay
    (inline `// port:` in clocks/decay.rs, no fn), TrainCar.Spawn ("no this"), TrainCar.SetTheRestFromFrontWheelData
    (secondary tag on train_car.rs `spawn`), TrainTrackSpline.* (`&TrainTracks` isn't Clone, and the probe's `this` has
    no position to pick the spline). PlayerEyes.set_bodyRotation: probing it NREs the tap in BasePlayer.ServerInit at
    save load (EntitySave of a half-built player); needs a tap guard. Next: field setters for the boat fields above.
  - Breadth core ports with no caller (`vehicle/mountable_port.rs` DoServerDestroy, DirectlyMountable,
    DisableTransferProtection, DismountCheckSkipVehicles, IgnoreChildEntitiesForDismountClipChecks;
    `combat/health_port.rs` SetMaxHealth/OverrideMaxHealth; `entity/state_port.rs` get_Weight;
    `networkable_port.rs` KillMessage): wiring them replaces inline code (behaviour-changing pushes).
  - 148 unwired rsf-vehicle breadth ports (modular, mountable, modular_inventory, ground, horse_parts,
    train_car, games, mount_points, world, stats, …): rsf-server implements none of their `XEnv`
    sub-traits yet. The rsf-vehicle vector harness (`vector/mod.rs`) dispatches only the old `Vehicle`
    ports, so capturing vectors for them also needs an oracle `XEnv` per family.
  - Horse legs: unchanged (§ Horse legs).

### Wiring pass (fix-wire-veh, worktree /srv/agents/work/rf-wire-veh, logs out/wireveh/)

- Baseline master a5e264d3b: vehicles 391 called, 292 covered, 94 verified. Pushed a7ae50e7a (fixgate ALL
  186/186): 106 verified (`porttags progress --systems --coverage last-rf-wire-veh-1224590`).
- Wired, byte-identical (ab-bytes vs master on car2-damage, vehicles2-horseupdate, netvis-dismountkill,
  vehicles5-carshove, ai5-roam: only coverage.json differs, plus kill-site line numbers in det-spawns):
  - `kill.rs` destroy: `mountable_port::do_server_destroy` for BaseMountable kinds only. Master called
    `dismount_all_players` for every kill, which gave false DismountAllPlayers/KillAllRemainingScientists hits.
  - `dismount_pos::failure`: `mountable_port::dismount_skips_vehicles` / `dismount_ignores_children`
    (PlayerBoat overrides split out). The child ignore has no rsf-antihack support: `TODO(exact)` there.
  - `schedule/invokes.rs`: `Invoke::KillMessage` and `Kill(KILL_MESSAGE)` run `networkable_port::kill_message`
    (`#[track_caller]` keeps the spawnlog kill site).
  - Pure rsf-vehicle ports with `cover::hit`: `modular::central_locking_is_on` (lock.rs player_can_use),
    `car_save::code_lock_save` (saved.rs network_form), `horse_parts::seat_capacity` (engine/horse.rs
    max_mounted), `world::material_at` + `terrain_material` (engine/ground.rs ground_material).
- Gate note: the first fixgate run failed corpse2-ownerpair (exit 101), corpse-gather and combat7 because their
  replays were cut short under load (ours.jsonl stops early). det-twice -j 6 showed 0 differ (out/wireveh/det1),
  and the re-gate passed.
- Still blocked:
  - `DirectlyMountable`: `mount::wants_mount` folds WantsMount → vehicle WantsMount → BaseVehicle.AttemptMount
    into one `vehicle_of` match. Wiring it means restructuring that dispatch as its own behaviour push.
    `dpv::refuses_mount` takes the clicked target.
  - `DisableTransferProtection` (mountable_port, rsf-vehicle mount_points): only PostServerLoad's
    `Invoke(DisableTransferProtectionIfEmpty)` reaches it, and a live snapshot skips PostServerLoad. Needs a disk-load
    scenario.
  - `get_Weight`: its census callers are UpdateMoveSpeedFromClothing (needs the ItemModWearable.weight truth lacks)
    and IsPlayerTooHeavy (not in the census).
  - SetMaxHealth/OverrideMaxHealth: max health lives in 4 stores (Restored override, balloon `HabEquip`,
    module item condition, horse breed via `truth::horse::record_max_health`), read by `clocks::decay::max_health`
    and `combat::hurt::server_init`. Wiring means one `MaxHealthState` written by RidableHorse.Load→ApplyBreed
    (the only reached caller) and the balloon armor's Added (no entry reaches it). Watch the load path:
    vanilla's `SendNetworkUpdate` is a no-op while loading. Plan it as a behaviour push.
  - The XEnv ports: see § Body split pass below.

### Body split pass (fix-veh-body, worktree /srv/agents/work/rf-veh-body, logs out/vehbody/)

- Push 1 (pure refactor, master b083afc0d; fixgate on 6 entries ok, gate out/gate/rf-veh-body-20261122-114203):
  - rsf-vehicle `entity::BodyEnv: EntityEnv` holds the 6 rigidbody leaves; only HorseBodyEnv, GroundTickEnv,
    GroundPartsEnv, TrainCollideEnv, VehicleBaseEnv, ModularBaseEnv extend it.
  - rsf-server `vehicle::engine::WorldEnv` implements EntityEnv (`entity_env.rs`), InventoryEnv and HorseEnv
    (`horse_env.rs`). Containers land in `WorldEnv::containers` (the id is the index; the caller takes them).
    Leaves with no server side `unimplemented!("<vanilla member>")`: towing, BaseModifiers, invokes,
    CreateEntity/Spawn/SetParent/Hurt/Explode, every max-health leaf (4 stores, item above), ProjectOnPlane.
  - Wired: `horse_inventory::server_init` → RidableHorse.InitContainers / PreServerLoad / LoadContainer /
    CreateInventories / CreateStorageInventory / CreateEquipmentInventory / CreateInventory; `saved.rs`
    network_form → ModularCarCodeLock.Load. Each has `cover::hit`; all 6 gate entries hit all 8.
  - Retired rsf-vehicle `mountable_do_server_destroy` (and MountEnv `dismount_all_players` /
    `all_mountables_remove`): BaseHelicopter.DoServerDestroy calls `base_do_server_destroy`.
  - A/B (tools/ab-bytes.sh, master b083afc0d vs out/vehbody/bin1) on vehicles2-horseupdate,
    vehicles3-horsedecay, decay-vehicles-s20, car2-damage, vehicles5-carshove, netvis-dismountkill: control 0
    diffs; branch only coverage.json (+8 tags, 0 dropped). Vehicles verified on those 6 entries' coverage 96 → 102.
- Push 2 (pure refactor, base 7b0089135; fixgate out/gate/rf-veh-body-20261122-120413):
  - WorldEnv implements ModularEnv, StorageEnv, ModularItemEnv (`engine/modular_env.rs`); only
    `total_sockets` has a body. `modular_load::post_server_load` runs CreateModuleInventory,
    CreateChassisInventory (giveUID false) and GiveUIDs; the ctor's chassis item stays `LoadedChassis`.
  - Reachable leaves (static): create_container, give_uid, set_capacity, total_sockets, set_can_accept_item
    ("ModularVehicleInventory.ItemFilter" → Accept::Any, TODO(exact)), set_slot_is_reserved
    ("ModularVehicleInventory.SocketIsUsed" → nothing, TODO(exact)). No panicking leaf is reachable.
  - Vanilla's `maxStackSize = 1` on both containers now reaches ours (was 0): no byte change.
  - A/B vs out/bin/7b0089135 on car2-damage, vehicles5-carshove, deaths2-carrepel-s31, decay-vehicles-s20,
    vehicles2-horseupdate, netvis-dismountkill: control 0 diffs; branch coverage.json (+11 tags over both pushes,
    0 dropped), det-spawns/randlog only file:line sites. Vehicles verified on those entries 96 → 105.
  - Gotcha: master moved mid-gate; A/B against the binary of the master you merged (`git merge-base`), not
    the newest out/bin, or master's own tag renames show up as coverage diffs.
- Open:
  - RidableHorse.SetSeatCount (engine/horse.rs ServerInit's `set_local(RESERVED9)`), blocker: the port needs a
    `Vehicle` model (none in a replay: `pins::replaying` returns before it exists) whose flags the server
    doesn't mirror into the world, a working `update_mount_flags` (BaseVehicle.UpdateMountFlags, RidableHorse.cs
    → BaseVehicle.cs:1431) and the Local scope's OnFlagsChanged chain (RidableHorse.cs:3282 → base chain),
    which master never runs at ServerInit. Proving it needs a horse-ServerInit vector (flags + invokes after).
  - EquipmentItemFilter: both horse containers accept anything (master's behaviour), `TODO(exact)` in horse_env.rs.
  - car_damage.rs (fix-hurt, 2026-11-22): server Hurt chain on vanilla's methods, vectors
    data/vectors/server/hurt (data/scenarios/hurt.txt). BaseVehicleModule.Hurt calls rsf_vehicle
    `module_hurt` (transfer protection + `module_vehicle`) with flag-only closures; ModuleHurt /
    Propagate / Accept stay server-side because the bench's callee tracing can't see rsf-vehicle
    calls (rsf-vehicle's `car_module_hurt` is a duplicate). Gib, OnDied (`repair.enabled`, `timeSinceDeath`),
    VehicleModuleEngine.OnHealthChanged and VehicleModuleStorage.DoServerDestroy's drop are ported.
    Open: OnDied's DismountAllPlayers / CarLock.RemoveLock; the tap writes id-less duplicates of
    nodes a call kills (server-hurt#51/#52 skip).
  - NEXT (before turrets): engine-part wear on a just-spawned car. The botfarm windows that
    `entity.spawn car_*` and `entid kill` it about 0.5 s later (itemact-throw-s31 #110, items-woundsave-s32,
    tapclock-loottags-s22, combat4-hurtparent-s16, itemphys-poses-s40, deaths2-carrepel-s31) now pair
    the engine storage's item_drop. Its differing fields:
    - `storageBox.contents.contents[].conditionData.condition`: vanilla 136.1–139.2 per part (Σ loss ≈ 18.8 in
      itemact-throw, i.e. one OnModuleDamaged of ≈ 37.7), ours 140 (max).
    - `…amount`, `…UID`, `…itemid`, `…slot`: these follow from the conditions. Ours' parts at max condition
      stack in pairs, and Item.CanStack only stacks max-condition items (Item.cs:1472-1476).
    Suspect: the spawned car's landing hit (DoCollisionDamage → module Hurt), which ours doesn't apply. Confirm
    with a repro and a watch on the engine module's health.
  - Not pure refactors (2026-11-22): modular_preset.rs (SocketsAreFree reads the module
    container, which the preset spawn doesn't fill), conditionals (per-ConditionalObject SetActive vs ours'
    whole-module compare; skipped).
  - Dead-car gib evidence: the hurt vectors (server-hurt#53 kills the wreck) and data/regress/car-gib-rocket
    (fix-projectile's rockets).

## Horse legs

- `crates/rsf-vehicle/src/legs/`: RidableHorse's `serverLegsAnimator` (FIMSpace LegsAnimator + FimpIK_Limb), unwired.
  Config from data/legs/ridablehorse.json (truth `legs.json`). `task port:queue -- FIMSpace.FProceduralAnimation.LegsAnimator.{Start,OnEnable,Update,LateUpdate}`
  is empty (census misses the virtual FimpIK_Limb Update/Init/PreCalibrate; ported by hand).
- Horse path: 2 legs, StraightDown Linecast from hips height, Detach on miss, `UseGluing` off (Gluing_Update returns at
  its blend check), `DisableCustomModules` on (LAM_RotationStability never runs), Mecanim null, spine_3 hub `Detailed`.
- `TODO(exact)` (`grep -rn 'TODO(exact)' crates/rsf-vehicle/src/legs`): every `LegsEnv::u_*` Unity built-in, the
  root-space matrix (vanilla caches `worldToLocalMatrix`), lossy scale, `SetPositionAndRotation`, unreached gluing/module/
  non-horse raycast branches.
- `LegsEnv` (new): `delta_time`, `time`, `unscaled_time`, `linecast`, `sphere_cast`, `body_velocity`, `u_*` leaves.
- Exact pass: wire into the horse tick (RidableHorse toggles `.enabled`, sets `HipsHeightStepSpeed`), capture vectors.

## Gotchas

- Never edit the worktree while a gate builds, tests or runs clippy: its stages compile the live tree (a mid-gate edit
  failed clippy-physx once). Park work as patches until regress starts.
- out/regress is shared: a re-pin overwrites the gate's store (hashes are blake3). Retire an old entry and pin its
  replacement in one branch commit.
- Vanilla's det tap isolates BoatAI's own draws (RSF_DET_ISOLATE; `rand::shared::isolated_range("BoatAI")`); the
  nested state classes use the shared stream. BoatAI OnTick runs in the next frame's ServerMgr.Update.
- `FlagsUpdateScope.Set` writes flags at once: an On cleared mid-step stops that step's burn.
- Vector probes: a piece's `graph` needs `parentEntity.uid` to reach its vehicle. Near shore, static colliders
  interfere (seat clipping, dismount points): use open water (`rsf.spawnat … y 0`); a horse wants flat field
  (`(-45,100)`); a gallop into rough ground ragdolls it.
- Repro: `fuel <heli> <itemid> [n]` (RPC_OpenFuel; `fill` opens nothing on a heli); ours ignores rsf.* console from
  a player; give the bot `god` or a SAM volley's splash kills it.
- A det A/B whose vanilla loaded a save needs `+rsf.save`; without it boot ids and PostServerLoad rows differ.
- PlayerBoat.cs is 2420 lines: read it in ranged slices or via `task rsre -- xref`, never whole.
