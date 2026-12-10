# fix-queue handover

Ready-queue pass over out/census/queue-ready-top40.txt (census reinstalled 2026-12-01), callees first.
Baseline (origin/master 6d6da1d97): covered 6239, verified 1981.

## Push 1 — ported and wired

| vanilla | ours | wired into |
|---|---|---|
| GameObjectRef.GetEntity | truth/game_object_ref.rs `Prefabs::get_entity` (prefabID = runtime_id) | Bradley CacheSpawnPrefabIDS, CH47 SpawnInternal (HumanNPC gate), BoatAI setup (SpawnScientist's HumanNPC gate) |
| BaseMonoBehaviour.LogEntry, RustLog.GetLevel | entity/rust_log.rs (levels all 0: never writes unless log.level is ported) | SendNetworkUpdate, _Immediate, _Position, _Flags, InvalidateNetworkCache, SetParent, Hurt(HitInfo), Heal x2, DestroyOnClient |
| SeekerTarget.SetSeekerTarget | rsf-vehicle/src/seeker.rs `SeekerTargets` (Dictionary slot order, LIFO free list) | unwired: GetBestForPoint unported, no host registry |
| FileStorage.Store | rsf-deploy/src/file_storage.rs `store` | unwired: the server keeps no FileStorage (signs use `crc`) |
| ArgEx.GetPlayerOrSleeper | entity/ext_port.rs `arg_player_or_sleeper` | admin mute/unmute target (a missing arg now searches "" = first player, as vanilla) |
| RustNavDoorGates.TryGetDoorWriteBounds | npc/navbuild/gates.rs `DoorNav::try_get_door_write_bounds` | CollectGateDoorsReaching (doorflags.rs still calls write_bounds on its own geo) |
| TrainTrackSpline.MoveAlongSpline(MoveRequest,..), MoveToNextSpline, MoveToPrevSpline | vehicle/engine/train_track.rs (split out of `walk`) | same callers; byte-neutral |
| DamageUtil.ShouldSingleHitSharedParentEntity | weapons/radius_damage.rs | unwired: RadiusDamage's shared-parent set not ported (TODO there) |
| BaseMountable.IsSeatClipping(BaseMountable,Vector3,Single,Int32,Vector3,Vector3) | vehicle/clipping.rs `seat_clipping_at` | vehicle clipping + ballista clipping |
| Vis.Buffer(Vector3,..) | building/vis.rs `buffer` (HandleIgnoreCollision mask) | building::vis::entities (behaviour: terrain bit off in ignore zones) |
| PuzzleReset.TryDDrawAIZone | spawn_group/puzzle_tick.rs (server.drawpuzzleresets off) | PassesResetCheck |

Also split out of the CH47 dispatchers (byte-neutral): CH47AIBrain.EgressState.StateEnter/StateThink,
LandState.StateEnter/StateLeave, FixedUpdate (events/ch47/states.rs, flight.rs `brain_fixed_update`).

Proof: ab-needed ALL (rsf-deploy linked). Full byte A/B vs c5fbeddb0 (out/queue/ab1, 232 entries):
every output equal except coverage.json and det-spawns.jsonl's `site` line (entity/mod.rs:171→172,
a `mod` line). Coverage gained in all 232: Vis.Buffer, LogEntry, GetLevel, BaseEntity.IsDebugging; in 1:
MoveAlongSpline/MoveToNext/MoveToPrev. None dropped. No entry reaches GetEntity's callers, CH47 states,
GetPlayerOrSleeper, TryGetDoorWriteBounds, seat_clipping_at or TryDDrawAIZone: those need vectors or
scenarios to claim.

## Push 2 — ported and wired

| vanilla | ours | wired into |
|---|---|---|
| PlayerLoot.AddContainer | loot/player_loot.rs `add_container` over `Looting.containers: Vec<LootRef>` (Inventory / Player slot / Corpse slot / Horse side); `OPEN_STORAGE` mission event | StorageContainer/ContainerIO/Dropped/Vending/IndustrialCrafter opens, RPC_LootPlayer, RPC_LootCorpse, SERVER_OpenLoot. `SendUpdate`, `IsLooting`, `FindItem` and `Clear` read the list |
| BackgroundTileBuilder.IsDefaultNavmeshSaveGated | npc/navbuild/queue.rs (the boot save gate frame) | land, synchronous_at |
| DensitySpawnPopulation.AnyBlockingNpcInRadius | spawn/def.rs; `SpawnWorld::brains_in_sphere` (populate/env.rs: live BaseNPC2 within r, their Spawnable population); truth `NpcRadiusCheckPopulations` → FilenameStringIds | SubFill's sample (Tiger/Panther/Crocodile populations, 300 m) |
| CH47AIBrain.InitializeAI, AddStates | events/ch47/brain.rs | Ch47 construction |
| MotorRowboat.ServerInit, Load | vehicle/engine/boat_decay.rs `server_init`, vehicle/boat_load.rs `load` | vehicle server_init, CheckInvalidBoat |

Proof: ab-needed ALL. A/B push-1 binary vs 1c99279ce over all 232 (out/queue/ab2): with randlog `at` and
det-spawns `site` (file:line) normalized, all equal except livestock-spawninit. There, AnyBlockingNpcInRadius
rejects samples, so later SubFill draws shift (its snakes move), and the regress state≠ drops 79→73
("better"). Coverage gained: AddContainer, ProcessMissionEvent, AnyBlockingNpcInRadius, MotorRowboat.ServerInit and Load.
None dropped. gather8-mutate-live FAILs equally in A and B against the new master ratchet, so it predates this push.

Tool: `tools/port-callers.sh Type::Method …` (README: tools/rsre § xref) lists vanilla callers with ours' tag sites.

AddContainer gaps (TODO(exact) in code): only `LootInventory` containers report onDirty (a sleeper's,
corpse's or horse's change waits for the next open); `Clear` still keys on the source; not wired: ShopFront's
customer inventory (ShopFront.PlayerOpenLoot not wired at all), Mailbox visitor's InputContainer (move
support needed), Workbench recycle bin (no upgrades), OnDied's re-loot of the new corpse.

## Push 3 — truth-extract tables wired

| vanilla | ours | wired into |
|---|---|---|
| ValidBounds.IsInsideInnerBounds (`worldBounds`), IsInsideOuterBounds | entity/valid_bounds.rs over `WorldInfo.valid_bounds` (validbounds.<size>.<seed>.json, `runtime::load_world`) | Test (tutorial groups → outer), kill_invalid_positions; physics `PhysicsWorld.outer_bounds` → GamePhysics.TestOuterBounds |
| TerrainPath.FindClosest, PreventBuildingMonumentTag.GetAttachedMonument | building/monument_tag.rs | unreached: autoFind tags are underwater-lab modules' (not placed); unit test matches vanilla's `closest` on every tag of both dumped worlds |
| ConstructionErrors.GetPreventBuildingMonumentTag | building/blocked_by.rs (split) | GetBlockedByErrorFromCollider |
| BaseEntity.get_Components | entity/components_port.rs (prefabcomps.json in `Prefabs.comps`) | SprayCan.Server_SetEntityColour (finds the colour component; UpdateColor TODO) |
| OnParentSpawningEx.BroadcastOnParentSpawning, HittableByTrains.OnParentSpawning | entity/components_port.rs (nested entities stay children.json's) | spawn groups, deployer, planner spawns; a HittableByTrains root within 5 m of a track gets `TrackUser` |
| PrefabAttribute.Library.Find(UInt32,Boolean), AttributeCollection.Find | truth/prefab_attributes.rs (`Prefabs.attributes`, Arc) | BaseNPC2.get_displayName (animal/mod.rs) → GetTranslatedNameFromEntity |

Proof: A/B master a46e44939 vs cf0c398a6 over all 232 (out/queue/ab3): equal except coverage.json,
det-spawns `site`, and ours.jsonl in drops-backpack-s9 and vehicles4-helispawn-s27, where the deploy toast
"Not enough space" became "Blocked by Cow" / "Blocked by Wolf": vanilla's probe returns those exact strings
(GetBlockedByErrorFromEntity). Regress 232/232 PASS on both sides. Coverage gained: get_Components,
GetPreventBuildingMonumentTag, BroadcastOnParentSpawning, AttributeCollection.Find, BaseNPC2.get_displayName.
None dropped.

## Push 4 (branch fix-queue4)

- BaseEntity.Load(LoadInfo): persist/load.rs `base_entity_load`, applied in `entity::saved::spawn_record`
  (clears `Transferring`, zeroes a NaN/∞ position in the record). The rest of Load stays in the restored
  record and the types' Loads (ours has no per-field Load).
- GetTranslatedNameFromEntity, HumanNPC: ScientistNPC / TunnelDweller / UnderwaterDweller phrases, else the
  Player name.

Proof: A/B e580c0a2e vs c43daccbc, all 232 (out/queue/ab4): only coverage.json differs (gained
BaseEntity.Load in every entry). The 23 regress FAILs are the same on A and B: both binaries predate
master ff6c954f2's ratchet.

## Push 5 (branch fix-queue5)

- BaseEntity.ForceUpdateTriggers/ForceUpdateTriggersAction: entity/force_triggers.rs. Teleport runs both
  passes and queues `Invoke::ForceUpdateTriggers` at `time - fixedTime + 1.5·fixedDelta` (exit-only rerun).
- SeismicSensor.FilterOutSensors split out of `notify` (rsf-io, byte-neutral).
- Restore path: `broadcast_on_parent_spawning` after each restored ServerInit (`lifecycle::init_restored`,
  `persist::load::spawn_records`), SaveRestore.Load's `Spawn()`. The corpus saves hold no HittableByTrains.

Train signals with trains.2000.2026.json (held, not installed): vanilla's 2341/2258 Red (0x80) and
1195/2106 Yellow come from live, unsaved tunnel workcarts (workcart.entity.prefab 2059952138 spawns in
20 regress taps, none in any window.sav). Vanilla refreshes on restore (ServerInit → SetUpSignal →
RefreshLightState, server lightState starts None), so this isn't stale flags. The fix is porting the
tunnel-workcart spawn once fix-truth-extract stages its path and data.

Open: sja2-firespread-s35's respawn Effect goes to conns 2,3,1 with push 5 (3,2,1 before), deterministic
per binary. Path: `combat::effects::send_unrouted` → `Groups::subscribers(g)` (entity/groups.rs, ordered
by subscribe history: `push_unique` / List remove, vanilla's `Group.subscribers`) → `Outbox::broadcast`
(keeps order). So the queued ForceUpdateTriggersAction invoke shifts some conn's subscribe/unsubscribe
of that group; find which (trace `Groups::subscribe`/`unsubscribe` around the respawn) and check it
against vanilla's order. The tap's `conns` list for that packet is sorted, so it can't arbitrate.

## Push 6 (branch fix-queue6)

- Tunnel workcarts: tools/replay `group_spawns.rs` pins unseen in-window `assets/content/vehicles/trains/`
  root spawns from tap `spawn` records (`WorldPin.group_spawn`); `spawn_group::pinned::spawn` places each as
  the first live group's (handler order, has room, lists the prefab) next spawn with vanilla's uid, through
  `spawn::spawn_one` (SpawnGroup.Spawn's body, split out). GroupTick stays lockstep-only.
- Window-start occupants (unrecoverable): `signal_pins.rs` pins the Red signals of the start/end saves;
  `vehicle::engine::train_phantom::occupied` holds their sections, the end set from a derived bound (4 light
  refreshes before the end save). data/pins.toml [none] "signals".
- Stale TODOs: deep_sea `wipe_weather_lerp` (entities.json curve); UpdateMoveSpeedFromClothing (`truth::wear`).
  Pending fix-truthdata2: ClothingMovements (`Wear::movement` keys it verbatim) and the batch-2 items
  (TrainEngine engineLocalOffset, MicrophoneStand sub-entity y, ConstructableEntity trigger, HBHFSensor r,
  WaterPump location). Tiger `_Name`s went to fix-gen2fsm.

## Push 7 (branch fix-queue7)

- fieldposes.json → `Prefabs::field_poses`, clothingmovement.json → `ItemDefinitions::clothing_movement`
  (truth/optional_tables.rs; fix-truthdata2 shipped the readers unloaded).
- TrainEngine.Hurt: hits within √2 m of the `engineWorldCol` box centre feed EngineDamageOverTime
  (vehicle/engine/train_damage.rs; list on `vehicle::Vehicle::engine_damage`); past `engineDamageToSlow`
  (200) in `engineDamageTimeframe` (10 s): Reserved10 + `Invoke::ResetEngineToNormal` after `engineSlowedTime` (8).
- MicrophoneStand.SpawnChildEntity at `IOSubEntitySpawnPos`; UpdateMoveSpeedFromClothing adds movementProperties.
- ConstructableEntity.CanRepair (combat/construct_block.rs): the trigger box's overlap at the hit stands in
  for `entityContents`; box + `interestLayers` from components.json `triggers` (staged with fix-truthdata3b:
  until installed, no trigger → always repairable, byte-neutral).

## Push 8 (branch fix-queue8)

- truth/triggers.rs: components.json TriggerDump records typed once (`Components::trigger_records`,
  `of_type`); fix-truth-extract owns it from here (trigger_refs, truthdata4 transforms). CanRepair reads it.
- TriggerHurtEx + TriggerMovement on networked hosts (vehicle/hurt_ex.rs, hurt_ex_fields.rs): enters/leaves at
  hurt::frame's physics step, ProcessQueues/OnTick invokes after hurt::ticks; state in the host's `HurtState.1`
  (inserted only once occupied). `entityContents` / `entityInfo` keep .NET slot order (`Contents<T>`).
  Open: trigger position = first collider centre until truthdata4's `$position`; fires' `enabled/` gate
  hardcodes Flags.On until its EntityFlag_Toggle dump; plugin OnEntityEnter hooks not wired for these.
- `damageEnabled` owners (hurt_ex_fields::owner_enabled): Bradley `|vel| > 2`; MagnetCrane On + Reserved8
  (off: no crane input ported, and its magnet trigger sits at the template pose, not on the animated arm).
- Same-step enter order: net id (hurt_volume::occupants), untested — vanilla's OnEntityEnter probes lack
  the trigger; the carhurt/carshove/heli/siegehurt probe sets record name + position for the next capture.

## Push 9 (branch fix-queue9)

- TriggerMount.CheckForMount (vehicle/trigger_mount.rs): a Mount record's `Slot` queues the 3.6 s check,
  then `mount::vehicle_attempt_mount`.
- `truth::triggers::HostFrame` is the one place trigger records go to world space; `entity::trigger_frame`
  builds it for an entity host (`$rootScale` required on prefabs with trigger records; truth_root_scale test).

## Push 10 (branch fix-queue10)

- TriggerLadder on entity hosts is a fourth hurt_ex `Kind` (ladders, hatches, netting, trains, quarries):
  enter/leave drive `player_triggers::{enter,leave}_trigger`'s `onLadderCount` (`Player::ladders`),
  which feeds `standing::on_ladder` (FindTrigger) and antihack's `MoveContext.on_ladder` (CachedState.IsOnLadder).
- Monument ladders (world/monument_ladders.rs): monumenttriggers.json records placed by the map's
  prefabs (`HostFrame`, map scale over `$rootScale`), cached by `net_cached::key_cached`; `$entity`
  records are left to the entity's own. Tests: tests/server/tests/ladder_count.rs.
- vehicle/hurt.rs split (fix-hurtsplit): OnTick + GetSpeed in vehicle/hurt_tick.rs.

## Push 11 (branch fix-queue11)

- NPCSpawner.PostSpawnProcess (spawn_group/spawn.rs): `AdditionalLOSBlockingLayer` from spawngroups.json
  (`Group::los_blocking_layer`), read through `Instance` (`members::los_blocking_layer`) into
  HumanNPC.CanSeeTarget's mask (npc/brain/zones.rs). Open: `VirtualInfoZone` (cargo/junkpile zones in
  npcs.json `entityZones`; Gen1 brains don't read them), the navigator's `Path` / `AStarGraph`.
  A/B: no regress entry exercises it (unproven; parity-only).
- Gotcha: det-spawns.jsonl's `site` is file:line, so a line shift in spawn.rs is a false DIFF (push 11's
  events28-keycard). If it bites again, propose keying it by fn name.

## Push 12

- ConvarControlledSpawnPointPopulation.Initialize/GetSpawnPosOverride (spawn/spawn_point_pop.rs,
  populate/spawn_points.rs): points from truth spawnpoints.<size>.<seed>.json (2000.2026: 21 Motorbike,
  no Bicycle); SpaceCheckingSpawnPoint.IsAvailableTo on the live world via `populate::env::Live`.
  Open: `spawningActive` (assumed true), RadialSpawnPoint's GetLocation. A/B: 0 of 251 changed.

## Push 13–14

- 13: RoomOcclusionManager.OnEntitySpawned/OnFillerChanged (base/room_occlusion.rs): no-ops while
  `subscribed` is false (no partition).
- 14: EnvironmentManager.Check (world/env_volumes.rs) over truth envvolumes.<size>.<seed>.json (both
  regress files checked against their world's spawngroups); BaseEntity.IsUnderground (entity/underground.rs,
  5 s cache on `Player::underground`, sim::realtime) read by TriggerRadiation and PuzzleReset's
  ignoreAboveGroundPlayers paths. Open: convex MeshCollider volumes (underwater labs, oilrig tubes: no
  meshes), entity volumes (`$entity`), a non-player's cache, radiation zones ours evaluates by reach
  (vanilla: trigger membership) so the cache can refresh on other frames. No corpus entry reaches it.

## Push 15–17

- fix-crane: MagnetCrane input, engine requirements, fixed update (vehicle/engine/crane.rs) and save;
  physics hooks are TODO(exact) no-ops (commit body lists them). Crane fields 3859/3927 vs truth.
- fix-effectvis: BaseEntity.IsEffectVisibleTo (guns/broadcast.rs, both SignalBroadcast lists);
  SpawnHandler EnvironmentVolumeCheck (populate/validate.rs over env_volumes::check_obb).
- fix-enginesplit: engine `server_init` moved verbatim to vehicle/engine/init.rs (mod.rs under 300).
  ab27 (full, vs da79932a0): only randlog's `at` moved (the DPV ServerInit draw); state, draws equal.
- Open: ours draws VehicleTerrainHandler.DoTerrainCheck where vanilla's census has none. RandCensus
  patches every Random caller, so vanilla really never draws: its vehicles stay IsStationary
  (Reserved7). Next: Reserved7 at load, then equipOnPickup (branch wearpickup), DeepSeaManager.IsInsidePortal.

## Skipped (with reason)

- MotorRowboat.Save: ours writes no `motorBoat` (restored boats keep the loaded one); adding it changes
  fresh boats' snapshots — vehicles' call. DisableTransferProtection: no Nexus transfers (unreachable).
- ConvarControlledSpawnPopulationRail.GetSpawnPosOverride/SubFill: needs TrainTrackSpline.SidingSplines
  and HasAnyUsersOfType; still `rejecting_override` (spawn-point populations: push 12).
  TODO: above-ground rail — procedural rails (TerrainMeta.Path.Rails, Hierarchy 2), GenerateRailMeshes'
  sidings, the Rail override/SubFill. Truth `sidings` is empty on both regress maps (vanilla rejects too),
  so it needs a corpus world with above-ground rail (3000+ maps usually have the ring).
- Vectors for push-1's unreached ports: none cheap. CH47 states need the bench's heli lending plus new
  probes and a vanilla recapture of ch47.txt; GetPlayerOrSleeper takes a ConsoleSystem.Arg (no bench
  builder); GetEntity callers / seat clipping / door bounds are inside spawn/physics paths no scenario reaches.
- PoolableEx.AwakeFromInstantiate: engine (Poolable behaviour enable), no ours equivalent.
- DeepSeaManager.IsInsidePortal: portals not modelled in rsf-io Climate.
- BaseCorpse.get_IsSleeping: animal food detection (livestock/gen2 area).
- EnvironmentManager.Check: no EnvironmentVolumes in the physics world.
- SprayCanColorChangeEntityComponent.Server_UpdateColor: needs EntityColorSwapLookup's datasets (not dumped).
- FindBone/BuildBoneDictionary/BoneDictionary.FindBone: ours keys bones by hash (truth bones.json).
- Gen2 nav save gate / AnyRegistered / AddSingleBuiltTileOnMainThread / MeshCache.TryGet: nav save not modelled.

## Push 18 (fix-wearpickup)

- GetIdealPickupContainer's equipOnPickup branch (item/give.rs) + Item.GetItemVolume; "dropped" =
  `gather::give::give_world_item` (WorldItem.Pickup only). ab30 (full): gather8-auto-s8 better;
  combat2-deathmarker-s3 Regress-Accept (a359's wear sends 23 = vanilla's 23, A 17; the new extras pair
  ours' belt over-send, 50 vs vanilla 19). Open: the worn shield's `metalshield.entity` spawn;
  tryWearClothing / BackpackOverflow / CanWearItem left to fix-emit.
- Next: occlseen-hunt-s2 (holster invoke at the add/remove site, holster.rs watch_holdables), Reserved7.

## Push 19 (fix-holsterorder)

- occlseen-hunt-s2: UpdatedVisibleHolsteredItems is scheduled after each message for every player whose
  inventory it changed (`holster::watch_touched`, change tick bumped per message in conn/dispatch.rs), so
  in arrival order as vanilla's in-RPC Invoke; the frame-end `watch_holdables` stays for the rest.
  ab32 (full): 59 entries' ours.jsonl reordered, all pass. Shows on occlseen-hunt-s2 once fix-worldtruth lands.
- TODO(exact) gaps: vanilla's InvokeHandler.QueueAdd re-adds a pending invoke per add/remove, so a
  message whose net holdables are unchanged still re-times it (ours: net diff; tracking events needs the
  ~56 direct item-list mutation sites); two players touched by one message go in query order.
- Queue: belt UpdatedItemContainer over-send (50 vs vanilla 19, combat2-deathmarker-s3), worn shield's
  metalshield.entity, Reserved7 leftovers after fix-car-sim18, queue18, GenerateOceanPatrolPath.

## Push 20 (fix-metalshield)

- Belt "50 vs 19" was a tap artifact: vanilla tap.jsonl logs a multi-recipient send as one row
  (see docs/net/TAP.md:66). Real recipients: vanilla 53, ours 50. No over-send to fix.
- persist/rehydrate.rs `held()`: an unparented saved held entity (ItemModEntity, limitNetworking until
  ParentToPlayer) now gets `Held` with no owner; it keeps `Restored` so the disk save still writes
  ioEntity/boomBox (dropping it: ab34, 32 FAILs). TODO(exact): held entities parented to racks/corpses
  keep their saved state.
- ab35 (ab34's 37): all pass; combat2-deathmarker-s3, drops-backpack-s21, physics-corpse-settle better.
- Next: same-message updateditemcontainer role/count cluster (shared-cause look), then the causeattr
  port queue (server_addmarker, unlock minigame, signalfromserverex, cui.*, door_barricade, ...).
