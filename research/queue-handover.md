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

## Skipped (with reason)

- MotorRowboat.Save: ours writes no `motorBoat` (restored boats keep the loaded one); adding it changes
  fresh boats' snapshots — vehicles' call. DisableTransferProtection: no Nexus transfers (unreachable).
- ConvarControlledSpawnPopulationRail.GetSpawnPosOverride/SubFill: needs TrainTrackSpline.SidingSplines
  and HasAnyUsersOfType; still `rejecting_override`.
- Vectors for push-1's unreached ports: none cheap. CH47 states need the bench's heli lending plus new
  probes and a vanilla recapture of ch47.txt; GetPlayerOrSleeper takes a ConsoleSystem.Arg (no bench
  builder); GetEntity callers / seat clipping / door bounds are inside spawn/physics paths no scenario reaches.
- BaseEntity.get_Components, OnParentSpawningEx.BroadcastOnParentSpawning, PrefabAttribute.Library.Find:
  no per-prefab component/attribute list in truth (components.json has selected ones). Needs an extractor field.
- PoolableEx.AwakeFromInstantiate: engine (Poolable behaviour enable), no ours equivalent.
- ValidBounds.IsInsideOuterBounds: `worldBounds` not extracted.
- DeepSeaManager.IsInsidePortal: portals not modelled in rsf-io Climate.
- BaseCorpse.get_IsSleeping: animal food detection (livestock/gen2 area).
- SeismicSensor.FilterOutSensors: rsf-io (ALL A/B); inline filter in sensors.rs `notify`.
- EnvironmentManager.Check: no EnvironmentVolumes in the physics world.
- PreventBuildingMonumentTag.GetAttachedMonument: autoFindMonument needs TerrainMeta.Path.FindClosest.
- FindBone/BuildBoneDictionary/BoneDictionary.FindBone: ours keys bones by hash (truth bones.json).
- Gen2 nav save gate / AnyRegistered / AddSingleBuiltTileOnMainThread / MeshCache.TryGet: nav save not modelled.
