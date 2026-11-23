# Core-type breadth ports (rsf-server)

Core types port into rsf-server itself (decision 2026-11-21): new files only, `pub fn` + `/// port:` +
`#[crate::probe::hit]`, unwired; every tag gets a `Vector-Skip` trailer. One section per agent.

## Players

Branch `fix-port-player` (worktree /srv/agents/work/rf-port-player). Types: BasePlayer (+nested),
PlayerInventory, PlayerEyes, PlayerLoot, PlayerMetabolism, PlayerModifiers, PlayerBelt.

Start here
- Work list: BasePlayer.* is a `[closure] shared` glob, so `task port:queue -- BasePlayer` errors and
  `--ready` skips it. Sweep each census-called name instead: scratch `queue-all.sh <names> <out>`
  (rsre queue per name, `DOTNET_ROLL_FORWARD=Major` as Taskfile sets it; ~7 s/name). Output of the
  2026-11-21 sweep: out/port-player/queue-all.txt, own-type rows out/port-player/own-queue.tsv
  (235 queued, 198 ready). Names = census (out/census/26139947.json) minus tags on master + fix-port-*.
- Trivial getters (≤12 IL bytes: IsSleeping, IsAdmin…) aren't queued; ported anyway as callees.

Files (all unwired)
- entity/player_flags.rs — full `PlayerFlags` (`pf`), HasPlayerFlag, Is* predicates, isMounted/GetMounted/
  GetMountedVehicle, InSafeZone, TriggeredNoclip.
- entity/player_eyes.rs — PlayerEyes positions/rotations; `view_offset` derives NetworkUpdate's viewOffset.
- entity/player_move.rs — GetOffset/GetCenter, GetSpeed*, swimming, WaterFactor, AirFactor; `MoveScales`
  component holds clothing/weapon speed fields.
- entity/player_lookup.rs — FindSleeping/FindBot*, GetInfoInt/Bool, ConsoleMessage, Can/Mark Suicide/Respawn
  (on `CombatState`), EndLooting. player_net.rs — InjureState, network cache, spectators (none modelled).
- entity/player_held.rs, player_model.rs, player_misc.rs, player_life.rs, player_cleanup.rs, player_inv_find.rs,
  player_inv_events.rs, player_belt.rs, player_clothing.rs, player_triggers.rs (ladder count),
  player_missions.rs (`Missions`, no instances), player_stall.rs (stall/idle-kick, gesture stubs),
  player_state.rs (displayName, injure state, achievements: never, not official); loot/player_loot.rs;
  metabolism/player_core.rs; clans/player_kill.rs (HandleClanPlayerKilled).
- Tests: tests/server/unit/entity_player_misc.rs.

Done inline elsewhere (left; tag/merge in the exact pass)
- AntiHackPadding (entity/bounds.rs antihack_padding), WorldSpaceBounds (bounds.rs world_bounds),
  OnHealthChanged + LifeStoryHurt/Heal (combat/state.rs set_any_health), LifeStoryGenericStat (life_story.rs
  add_life_stat), LifeStoryKill players-only (combat/death.rs), EnsureUpdated (events/heli/targets.rs
  threat_level), UpdateWorkbenchFlags (craft/workbench.rs), ComputeObserverShouldSkipOcclusion +
  OcclusionShouldSeeAllPlayers (occlusion/pairs.rs), PlayerLoot.Check (loot/panel.rs loot_tick),
  UpdateRotationFromTick/OnReceivedTick (entity/tick.rs), PlayerEyes.position w/o crawl (bounds.rs eyes_position),
  PlayerMetabolism.ServerUpdate (metabolism/update.rs), PlayerModifiers.ServerUpdate (modifiers/tick.rs),
  PlayerLoot.AddContainer (ours has no container list), ServerEnforceViolations (rsf-antihack validate.rs enforce).
- Also inline: WoundInsteadOfDying (combat/wounded.rs), AttackerInfo (combat/attacker_info.rs), RunOfflineMetabolism
  (metabolism/offline.rs, flag-driven), tickHistoryCapacity (entity/tick_history.rs record), NetworkQueueList
  (groups.rs Subscriber.queue), NeedsSerialization* (net_cache.rs cached_for), fog lists/OnFogOfWarStale/
  SendFogImagesToClient (entity/loading.rs), ServerCurrentDeathNote (combat/death_marker.rs), BaseNetworkable
  CanUseNetworkCache's player branch (net_cache.rs can_use; player_net.rs mirrors it).
- Left (state not modelled): gestures, pings (TotalPingCount), receive-tick listeners, rigidbody, fog upload,
  UpdatePlayerStateMissionsData, Server_RequestValidMissionsUpdate, tickHistoryMatrix, PreInitShared.
- SetHostileDuration not ported: `UnHostile`'s map is private to combat/state.rs (needs a setter there).
- The PlayerServerStates frame loop (ServerCycle, ServerUpdateParallel, CachePlayerTransforms, GetWaterFactors×3,
  ServerCachePlayerInfo, ServerPreFinalize, FinalizeTickParallel, SendNetworkPositions, SendEntitySnapshots…)
  is ours' schedule (schedule/mod.rs, entity/admission.rs, entity/network.rs): not ported standalone.

Gotchas
- Private helpers can't be reused without editing existing files: VehicleParent and parentRotation are
  re-derived (commented) in player_flags.rs / player_eyes.rs.
- Clock: vanilla realtimeSinceStartup sites use SimTime here, matching ours' violation/suicide stamps (TODO(exact)).

Queue position / counts: see the latest SendMessage to main; regenerate with the sweep above.

## Entities

Branch `fix-port-entity` (worktree /srv/agents/work/rf-port-entity). Breadth pass: ports in rsf-server,
new `*_port.rs` files only, unwired (nothing calls them). Commit trailers carry `Vector-Skip` per tag.

Start here
- Queue for my types: `bash out/port-entity/queue-mine.sh` (also check.sh, test.sh) = `task port:queue -- <system>` for every
  `data/systems.toml` system, filtered to BaseEntity/BaseNetworkable/BaseCombatEntity/BaseMountable/Trigger*/
  GamePhysics/TerrainMeta/ServerMgr → `out/port-entity/mine.txt`. Census-unported (incl. ≤12-byte getters the
  queue skips): `out/port-entity/unported2.tsv`.
- Files (`out/port-entity/files.txt`): entity/{flags,hierarchy,state,transfer,trigger,entity_tree,networkable}_port.rs, combat/health_port.rs,
  vehicle/mountable_port.rs, world/terrain_meta_port.rs, physics/game_port.rs, conn/server_mgr_port.rs,
  privilege/cache_port.rs. Tests: tests/server/unit/entity_{core_ports,hierarchy_port}.rs.
- New components/resources (unwired state): `NpcFireManager`, `MovedLs`, `TransferProtection`, `TriggerBase` +
  `EntityTriggers`, `EntityTree`/`SpatialGrid`, `NetChildren`, `MaxHealthState`, `LastAttackedDir`, `Noise`,
  `Faction`, `MountableLists`, `SyncsMountedPlayers`, `PrivilegeCache`.

Existing inline code doing a method's job (exact pass: tag or merge, don't re-port)
- BaseMountable.GetMounted = `vehicle::mount::mounted_on`; BaseMountable.Save = `vehicle::mount::save`;
  BaseMountable.IsSeatClipping(6-arg) = `vehicle::clipping::clipping`.
- BaseEntity.GetLocalVelocityServer = `deployable::sam::velocity::local_velocity_server` (private).
- TerrainMeta.OutOfMargin is inline in `entity::valid_bounds::inside`.
- ServerMgr.OnEnterVisibility is inline in `entity::groups` (EnterVisibility's GroupEnter).
- BaseEntity.SetFlag/flags writes: `base::flags::set_local` (no InvalidateNetworkCache, no recursion); my
  `flags_port::set_flag_local` adds both. Merge into one writer.
- `privilege::decay::max_health` ignores `_maxHealth`/`maxHealthOverride`; `combat::health_port::max_health`
  reads them (`MaxHealthState`). Two tags of BaseCombatEntity.MaxHealth now.
- Same tags as other crates' Env ports (rsf-vehicle entity/mountable/mount_points, rsf-ai pet/hazards, rsf-io
  shared, rsf-deploy racks): SetMaxHealth, OverrideMaxHealth, TimeSinceLastNoise, GetInheritedDropVelocity,
  GetNearestBuildingPrivilege, BaseMountable.{DoServerDestroy,DisableTransferProtection,EyeCenterForPlayer},
  NpcFireManager.Add/Remove, TriggerBase.HasAnyContents. Mine are the rsf-server base versions.
- TriggerBase.OnEntityEnter/Leave/OnTriggerEnter: subclass inline in elevator/triggers, io/detector, vehicle/hurt, door_push.
- Ambiguous tag: `privilege/outside.rs` second line `BaseEntity.IsOutside` (no overload hint).

Not ported (why)
- BaseEntity.ForceUpdateTriggers/ForceUpdateTriggersAction: needs collider→trigger-entity mapping (trigger overlap
  on layer 262144 → `TriggerBase` entity); ours models triggers per system.
- BaseEntity.SetParent(BaseEntity,String,…), FindBone, Load, get_Components; BaseCombatEntity.OnAttacked(HitInfo)
  (queue: not ready), ShouldDropDeployableCorpse/TryDropCorpse (GroundWatch, Vis), ProcessAngleBasedShieldDetection
  (shields: fix-port-items/player), DebugHurt (vis.damage ddraw).
- BaseNetworkable save/stream/sync-var/occlusion families; TriggerParent jobs; GamePhysics batched (NativeArray) APIs.

Gotchas
- `bash-guard` blocks `cd X && …` and heredocs: scripts go through Write, run as `bash script`.
- Remote build adds `--message-format`: don't pass your own.
- Trailer names have no parameter list (`Vector-Skip: BaseEntity.Distance2D: …`).
- Overload hints: generic params without arity (`List`, `Func`), arrays as `BasePlayer[]`.

## Items

Branch `fix-port-items`. Types: Item, ItemContainer, ItemDefinition, ItemManager, ItemMod*, DroppedItem,
DroppedItemContainer, StorageContainer, LootContainer.

**Model.** `rsf-server/src/item/graph/` is an arena `ItemGraph` mirroring vanilla's pointer graph so methods port
line by line: `ItemRef`/`ContainerRef` handles, `GItem`/`GContainer`/`GDef`/`GEntity` nodes (entity.rs is the
slice of an entity item code reads). The live server still runs the owned tree in `item::*`.
Exact pass: move live item::* onto ItemGraph (or bridge it); a project of its own, not per-fn wiring.
- Engine side effects are queued in `ItemGraph.effects` (effects.rs), never applied.
- Container delegates: `GContainer.subs` (delegates.rs). `subscribe`/`unsubscribe`/`assign` = `+=`/`-=`/`=`;
  `fire` runs graph handlers in place and queues `Effect::Hook` for `Handler::External`. `Func<bool>` = last.
- `uids` queue = Net.sv.TakeUID: container, item and spawned-entity ids share one stream (order is output).
- `random`/`random_ints` queues stand in for Unity Random. TODO(exact): per-site streams (see rng memory).
- Item mods: `GDef.mods` (`ModEntry{object, kind}`); siblings = same `object`; dispatch in mods/mod.rs.

**Files.** graph/{container_*, item_*, def, entity, accessors, manager, mods/*}; item/load.rs (ItemManager.Load, old model);
loot/{storage_container, storage_save, loot_container, dropped_container}.rs;
item_physics/{dropped_item, dropped_item_pose}.rs (rigidbody state; physics queries are parameters).
Tests: `tests/server/unit/item_graph.rs` (`test.sh item_graph` = `cargo test --profile sim
--no-default-features -p rsf-server --test server item_graph`).

**Already done inline elsewhere (left as is; tags may duplicate):**
- RemoveFractionOfContainer → combat/drop_container.rs (graph copy reuses its `shuffle`).
- StorageContainer.Save → persist/disk.rs; ServerInit/DoServerDestroy/OnInventoryDirty also tagged on master.
- ItemModCookable.CycleCooking → item/cooking.rs, rsf-deploy ovens (graph queues `Effect::CycleCooking`).
- FoodSpoiling RefreshRefrigeration/OnParentChanged → clocks/spoil*.rs, refrigeration.rs.
- ArmorSlot.GetRandomSlotCount → item/contents.rs `armor_slot_count`.
- Item.MoveToContainer/CanStack also exist on the old model in item/moves.rs.
- Master already tags most LootContainer/StorageContainer/DroppedItemContainer/DroppedItem lifecycle methods
  (FillLoot, SpawnLoot, RPC_OpenLoot, PlayerOpenLoot, CalculateRemovalTime, IdleDestroy, SettleOnGround …).

**Open TODO(exact)** (`git grep -c "TODO(exact)" -- crates/rsf-server/src/item/graph crates/rsf-server/src/loot
crates/rsf-server/src/item_physics/dropped_item*`): Item.Drop/DropAndTossUpwards (queued), OnBroken, base-class
calls owned by fix-port-entity (BaseEntity.ResetState/DoServerDestroy/OnParentChanging), per-slot oven temp,
IIdealSlotEntity per player/item, ItemModContainer worldWeightScale/maxWeight not in `ContainerMod`,
DroppedItem flow impulse + SleepCheck invoke (Random draws), Vector3.normalized cutoff.

**Queue.** `task port:queue -- <T.M>`; my-type list builder: scratchpad `mine.py` (census-called vs
`git grep "/// port:" origin/master`). Breadth queue empty for these types (Nov 13 census).
ItemModProjectileMod subclasses are not ported (ServerProjectileHitEntity only logs them).

**Gotchas.** Flag constants: read the decompile (ItemDefinition.Flag.Backpack = 8, BaseEntity Reserved1/2/3 =
0x80/0x100/0x200, Reserved6 = 0x4000, Disabled = 0x40, Open = 8). Vanilla null-derefs are kept as TODOs,
not reproduced as panics.

## World

Branch `fix-port-world` (worktree /srv/agents/work/rf-port-world). Types: Climate, ConVar.Weather, World,
HeldEntity, BuildingBlock, BaseProjectile, DeepSeaManager, TerrainMeta/WaterSystem leftovers, Buoyancy,
Trigger*, BaseSculpture, ProceduralDynamicDungeon, MarchingCubesGenerator. Not FIMSpace, Analytics, events.

Start here
- Work list: `out/port-world/unported.tsv` (census-called, untagged on master + fix-port-*, my types);
  `bash out/port-world/queue-all.sh` = rsre queue per name → queue-all.txt / queue-rows.tsv (~40 min).
- Scripts: out/port-world/{check.sh, test.sh <filter>, trailers.sh} (trailers = one Vector-Skip per new tag).
- Tests: tests/server/unit/world_{,misc_}ports.rs (`test.sh world_`); rsf-farm/rsf-vehicle unit tests.

Files (all unwired)
- rsf-farm: weather_preset.rs (WeatherPreset scalars, Reset/Set, BiomeFogMults), climate_state.rs (`Climate`
  singleton: Awake, presets lookup, property getters/setters).
- rsf-server world/: weather_convars{,_fog}.rs (60 ConVar.Weather getters over `Option<&Climate>`),
  world_port.rs (`WorldStatics`: World names/props, MurmurHash), terrain_meta_maps.rs, water_system_port.rs.
- entity/held_port.rs (HeldEntity), building/block_port.rs (`BlockState`), guns/projectile_port.rs,
  deep_sea_sync.rs (DeepSeaManager weaver sync vars, getters, Save), deep_sea_misc_port.rs (portal bounds).
- entity/trigger_{subclass,overrides,base_misc}_port.rs: Trigger* InterestedInObject filters, TriggerParent
  active list, HurtNotChild/Notify/Comfort/Achievement overrides, TriggerBase registry + exclude mask.
- deployable/sculpture_port.rs, spawn_group/dungeon_port.rs, vehicle/engine/world_spline_port.rs,
  world/world_misc_port.rs (WorldConfig, WorldPositionGenerator, WorldItem).
- rsf-vehicle buoyancy.rs (`BuoyancyEnv: MarineEnv`: sleep/wake state machine, submerged drag swap).

Decisions
- ConVar.Weather: `ConsoleVars`/`ReplicatedVars` are string tables, not per-var getters, so the getters are
  new fns over the rsf-farm `Climate`; live replicated values unchanged.
- rsf-io `climate::Fields` (6 fields) and rsf-farm `WeatherPreset` (all scalars) duplicate; exact pass: merge.

Inline elsewhere (exact pass: tag/merge, not re-port)
- Climate.StartRainGraceCheck = metabolism/rain_grace.rs `restore` (next_check = now + 10, private fields).
- BuildingBlock.ShouldUseCastNoClipChecks = entity/cast_noclip.rs; ServerInit = building/spawn.
- BaseProjectile.SetLightsOn = npc/weapon.rs set_lights_on (my tag wraps it).

Not ported (why)
- BaseProjectile GetAttackEffect/IsSilenced/GetAIAimcone/recoilProperties/Mods*: mod `isSilencer`,
  `aiAimCone`, recoil assets not in truth. DelayedModsChanged needs ProjectileWeaponMod.Mult.
- DeepSeaManager colliders/sea floor (engine), GetWipeWeatherLerp's curve (TODO, closure), ResetTimeToNextOpening
  IsInsidePortal (static bounds not modelled). TriggerDeepSeaPortal.OnEntityEnter (teleport flow: events).
- TriggerParent jobs (Gather/Commit/RunAreSwimmingChecks/DisposeInternalState), TriggerSafeZone OBB checks,
  TriggerPlayerMovePos.FixedUpdate, Buoyancy DoCycle/jobs; MarchingCubesGenerator (mesh jobs, no server state).
- ProceduralDynamicDungeon CellInstantiate/RetireCell/CreateAIZ/UpdateNavMesh: engine/nav.
- WaterSystem GetHeightArray*: needs OceanSimulation + shore maps. TerrainMeta engine components.

TODO(exact): `git grep -c "TODO(exact)"` over the files above.

## Core tail

Branch `fix-port-core3` (worktree /srv/agents/work/rf-port-core3). Types: BasePlayer, BaseEntity, BaseNetworkable,
NetworkVisibilityGrid, ServerOcclusion, ConnectionQueue, WaterLevel, ServerMgr, GlobalNetworkHandler, DecayEntity,
GamePhysics, RelationshipManager, ClanManager, PlayerCorpse, Recycler, Workbench, BuildingManager.Building,
BuildingPrivlidge, TimedExplosive. Not Analytics, EventRecord, EACServer.

Start here
- Work list: `out/core3/unported.tsv` (census keys vs this tree's ledger, type-wide prose tags ignored), from
  the scratchpad `ledger.sh`. Rebuild: `rsre ledger --repo <dir>` on a symlinked copy, never the shared out/ledger.
- Scripts: out/core3/{check.sh, test.sh <filter>, trailers.sh}. Tests: tests/server/unit/core_tail_ports.rs.
- Queue position: every row of the 19 types is done, engine/job-bound or a live path left for tagging (below).
- Env methods added: none.

Files (all unwired)
- entity/visibility/grid_port.rs (NetworkVisibilityGrid ids, room groups, layers, visible-from), entity/
  {global_handler_port, networkable_groups_port, base_misc_port}.rs; occlusion/grid/grid_port.rs.
- conn/connection_queue_port.rs (whole ConnectionQueue; side effects returned as `QueueEffect`).
- building/building_port.rs, privilege/{privilege_port, decay_entity_port}.rs, deployable/farm/workbench_port.rs.
- physics/game_overloads_port.rs, weapons/explosive/timed_port.rs, combat/player_corpse_port.rs (ragdoll state
  never exists: no server ragdolls), io/recycler_port.rs (weaver sync vars), notify/relationship_port.rs
  (reputation, eviction), clans/manager_port.rs (singleton, backend type, save field).

Tag fixes (live code, hint only): GamePhysics overloads (rsf-physics game.rs, game_port.rs `List`1`),
WaterLevel GetWaterDepth/GetWaterSurface/GetWaterOrTerrainSurface/Test/GetWaterLevel, BaseNetworkable
GetCloseConnections/HasCloseConnections/GetNetworkTime.

Cleanup for main (not done here)
- entity/map_spawn.rs:97 prose "ServerMgr's" resolves type-wide: all 57 ServerMgr methods read as ported.
- ~480 unresolved tags in the ledger (spaced or C#-keyword hints, ambiguous overloads): many "unported" rows are
  live code. entity/visibility.rs:175 AddGroups has a bad hint.
- Live, untagged: GlobalNetworkHandler (entity/global.rs is cadence only), ClanManager.BuildActionResult (overload
  hint), visibility::global_network_group = BaseNetworkable.GetGlobalNetworkGroup (wrapped).

Not ported (why)
- BasePlayer: the tick/parallel pipeline (ServerUpdateParallel, FinalizeTickParallel, SendEntityUpdates,
  CachePlayerTransforms, GetWaterFactors jobs, …) and accessors of live state (eyes, inventory, playerCollider,
  estimatedVelocity): player systems own them; tag in the exact pass.
- BaseEntity/BaseNetworkable: ClientRPC overloads, ToStream/Save/Load/Spawn chain, UpdateNetworkGroup, occlusion
  group refs: live network/persist paths. PreProcess/PostProcess/InitFaces: prefab bake (engine).
- ServerMgr LateUpdate/FixedUpdate/Initialize: main loop; DoHeartbeat/StartSteamServer/OpenConnection: Steam.
- ServerOcclusion jobs (CalculatePathsBetweenGridsJob, GenerateOcclusion*), GamePhysics NativeArray batches,
  WaterLevel GetWaterInfos/GetWaterLevels (jobs) and GetWaterInfoFromVolumes (WaterVolume triggers).
- TimedExplosive BlindAnyAI (AI brains), ExplodesUnderwater (WaterLevel.GetWaterInfo not modelled).
- RelationshipManager SERVER_ReceiveMugshot / Database: mugshot store (RelationshipManagerDB) not modelled.

TODO(exact): 23 in the new files (`git grep -c "TODO(exact)"`).

## Breadth pass round 5

Branch `fix-core5` (worktree /srv/agents/work/rf-core5). Task: the census-called methods of no system
(`porttags progress --systems`, row `(none)`), highest calls first.

Start here
- Work list: `out/core5/unported.tsv` = census names with no system minus every name a ledger tag resolves to
  (`task port:ledger -- --report out/core5/ledger.json`, then `python3 -I out/core5/unported.py <ledger> <out>`).
  `out/core5/groups/*.tsv` splits it by type family (`out/core5/groups.py`): games, missions, deploy,
  world, vehicles were ported by sub-agents (merged here; one agent per line from now on, per main);
  `rest` (core types, engine loops) is this branch's own; `skipped` is engine/analytics/other owners.
  Next: the "Not reached" list below, then `rest`.
- Scripts: out/core5/{check.sh <wt> [crates], test.sh <wt> <crate> <filter>, trailers.sh <wt>}; sub-agent rules:
  out/core5/sub-brief.md. Tests: tests/server/unit/core5_ports.rs; rsf-vehicle `pid` tests.

Files (all unwired)
- rsf-vehicle pid.rs (VacuumBreather PidController outputs, PidQuaternionController, QuaternionExtensions).
- world/{terrain_maps_port (ByteMap, TerrainPlacementMap.GetBlocked, short-texel GetHeight01, GetSlope,
  TerrainMap.ForEach, ValidBounds.TestDist/DistToWorldEdge2D, BoundsEx.InnerDistToEdge2D, TutorialIsland
  groups), water_level_port (WaterInfo, GetWaterInfo ×3 over a new `WaterQueries` trait, Factor, InitialValidate,
  BaseEntity.WaterTestFromVolumes), statics_port (Radiation, Underwear.IsFemale, TagComponent, cave layer
  overrides, RecoilProperties)}.rs; entity/{input_state_port, scriptable_port, work_queue_port}.rs;
  autoturret/interference_port.rs; spawn_group/counters_port.rs.
- Tag-only (live code): rsf-antihack path.rs start/end = TickInterpolatorCache.GetStartPoint/GetEndPoint.
- New traits: `world::water_level_port::WaterQueries` (water/terrain height, volumes, collision ignore).
- Sub-agents (merged; worktrees, caches and local branches removed):
  - vehicles (221 fns): rsf-vehicle {mount_misc, fuel_misc, bike, boat_ai, boat, train, crane, air_misc, steering,
    ride_misc, modular_misc}_port.rs; new traits only in those files (RepelEnv, BikeBodyEnv, SplineEnv, …).
    Split by responsibility in fix-unity2 (vehicle_module, inflatable, cargo_ship, magnet, complete_train,
    vehicle_push, bike_stab `_port.rs`).
  - deploy (~410 tags): deployable/small/*_port.rs (bags, beehive, boat station, buried items, coop, shelters,
    vending, vines incl. VineLaunchPoint, junk piles…); rsf-deploy syncvars/ (weaver sync vars of 12 classes).
  - world (282 fns, 51 files): combat hit_info/combat_log/corpse/effect_init, metabolism attribute, decay grade,
    persistent timers, map helper, game mode, monument blocker, powergrid, server projectile, ground watch,
    construction, entity links, resources/dispensers, spawn points; trait `StateStore`.
  - games (299 fns): deployable/games/{pool_*, card_*, darts, spinner}_port.rs (pool physics engine included),
    notify/mission_*_port.rs, events/halloween_dungeon_port.rs, path nodes/AStar (pool_game_state,
    pool_layout split out in fix-unity2).
  - Unity math (fix-unity2): rsf-unity now ports Vector3 Lerp/ClampMagnitude/ProjectOnPlane/SmoothDamp/
    Distance2D, Vector2.Reflect, Mathf.PerlinNoise/SmoothStep, Quaternion RotateTowards/SlerpUnclamped/
    LerpUnclamped, Transform.Rotate, Matrix4x4 TRS/rotation/*/==/MultiplyPoint, BoundsEx.Transform, each
    against MathOracle rows (crates/rsf-unity/tests), plus Vector3 Slerp/SlerpUnclamped (legs call it) and
    Matrix4x4.rotation's singular/mirrored branch: player 0x1889d10 SVD lifted by tools/sse-lift into
    unity/generated/ (0 skipped rows). Shredder pose + Perlin sway: deployable/small/shredder_pose_port.rs
    (unwired). Open: spinner/sky-lantern Transform.Rotate (parent chain / unported FixedUpdate).
    AnimationCurve.Evaluate (rsf-ai root_motion, rsf-server deep_sea_sync) is blocked on data: each prefab
    curve's keyframes (time, value, in/out tangent, in/out weight, weightedMode) and pre/post WrapMode, from
    the asset dump; then port the native evaluator (Hermite + weighted Bezier) against oracle rows.
- Untaggable: AStarNodeComparer's explicit `IComparer<AStarNode>.Compare` (porttags can't spell it), JunkPile
  coroutine `get_Current`.
- Not reached: Blackjack + card round flow, Pooltable spline/mountable, Drone.FixedUpdate, RecyclerConfig,
  ShopFront, PagerEntity, MiningQuarry, CargoShipContainer, ~30 one-method deploy types (locks, ovens,
  growables), LootSpawn, EnvironmentVolume*, BaseMission.PositionGenerator.

Not ported (why)
- BasePlayer/BaseEntity/BaseNetworkable accessors and pipeline (get_eyes/inventory/playerCollider, ToPlayer,
  ServerUpdateParallel, SendEntitySnapshots, ToStream/Save chain, occlusion lists): ECS components/live
  network paths; tag in the exact pass (see § Core tail).
- Live, untagged (exact pass: tag): NetworkVisibilityGrid.Layer.PositionToGrid/GridToPosition =
  entity/visibility.rs `Layer` (private).
- Engine: TerrainTexturing, OceanSimulation, Pre/PostUpdateHook, ServerMgr loops, TriggerParent jobs,
  GamePhysics batches, WaterCollision, MapImageRenderer, FIMSpace, MarchingCubes, analytics/EAC/profiling.
- DeepSeaManager.IsInsidePortal/IsInsideAnyPortal: `Bounds.Contains` and portal bounds not modelled.

## Exact pass

Branch `fix-core-exact` (worktree /srv/agents/work/rf-core-exact, gate worktree rf-core-exact-gate).
Task: make the most-called `(none)` covered-but-unverified ports provable. (none) verified 940 → ~967
(master wave coverage + own 8–10 entry runs; the merge wave gives the real number).

Method
- Work list: `out/core-exact/cands.tsv` (calls, name, nohit|secondary|suspect, tag sites), from the
  scratchpad `cands.py <wt> <ledger.json> <coverage.json> <shared.txt> <out>`; per-tag entry index
  `hitidx.py <run-suffix> <out.json>`; `cover.py` picks entries covering host tags.
- Each wiring calls the unwired breadth port at the live site of the vanilla method that calls it
  (decompile read per site), so the host's passing entries hit the tag. A/B vs master per push:
  every file identical but coverage.json and det-spawns `site` line numbers.

Pushes
1. 89f775dc3 (pure, 940 → 961): flags_port predicates via HasFlag; Door/locks/PlayerOpenLoot/SVSwitch/
   AnyMounted; CanInteract, CanHoldItem, OnReceiveTick, ShouldParent, kick-unresponsive, TeamUpdate,
   UpdateAcquaintancesFor, endloot, DoImmediateDemolish, teleportpos (player-flag ports, IsAlive,
   timeSinceLastTick); ValidBounds/GetHeight (TerrainMeta getters, OutOfMargin, NormalizeZ); Kill /
   SendNetworkUpdate_Flags (get_IsDestroyed); GetID (CoordToID).
2. f859b7af7 (behaviour, bytes unchanged): CanInteract IsTransferProtected/IsRestrained/crawl branch,
   OnReceiveTick IsTransferProtected, PlayerOpenLoot IsTransferring, ValidBounds.Test tutorial group
   (assert: unreachable, no groups 100..1000). Drops IsIncapacitated in entries that never crawl-check.
3. 32401edfc (pure): InputState Flip/IsDown/WasDown/WasJustPressed in OnReceiveTick (`tick::input_state`);
   BasePlayer.IsConnected and BaseNetworkable.ShouldNetworkTo split from secondary tags.
4. (pure): IsGod via IsAdmin/IsDeveloper/IsConnected; HasEntityInParents EqualNetID (not reached yet).

Open (not done; next agent)
- Still nohit in the core port files: IsDebugging, TriggeredNoclip + HasMovedInLS/ComparePos (ours'
  TriggerParent lacks the EntityMovementMask check: behaviour), BaseScriptableObject ops (live item
  code compares ids, not ScriptableRef), ByteMap, StartSetFlags/FlagsUpdateScope (live `flags::set`
  lacks InvalidateNetworkCache/OnFlagsChanged: merge = behaviour), get_IsNpc, IsBot (occlusion::supports
  takes `&Player`), GetNetworkPosition/Rotation (save takes `&Transform`), TerrainWaterMap.GetHeight01
  (ours' lerp is f32, the port uses `lerp_exact`: check bytes).
- Signage `RPC_UpdateSign`'s "!msg.player.IsAdmin" is ours' `is_admin` (admin OR developer): behaviour fix.
- rsf-npc NPCPlayer/BaseAIBrain (≈500M census calls) and rsf-ai rows left to their owners.

## Core vectors (round 6)

Branch `fix-core-vec` (worktree /srv/agents/work/rf-core-vec). (none) verified 972 → 1029
(`porttags progress --systems --rev 5ddefac5d` vs its base 282946f10).

Method
- Scenarios `data/scenarios/core-*.txt` + `replay probes-gen --vectors <sys> --when '{ prefab, frames }'`
  (new `--when`: a prefab filter keeps world entities' calls out). Capture on a k=24 vanilla clone,
  `vectors` extract, bench; only tags whose every vector passes with 0 skip are kept in data/.
- Gotcha: never probe `BaseNetworkable.get_PrefabName` under a prefab `when` (the filter calls it:
  infinite recursion, the server never finishes).
- This build has no `BaseEntity.SetFlag`; scenarios use `SetFlagLocal`. After `Die` a player tag is
  null: use `rsf.set pl lifestate Dead`.

Pushes
1. 1a47e8c2e (pure): 52 tags' vectors (core-entity/2/3, core-player/2/3, core-held, core-build, core-ore);
   probe-hit fixes: HasParent (no GetParentEntity), HasChild recurses, HasPlayerFlag's static overload
   is [AggressiveInlining] (no nested call), InjureState records, player_state::display_name owned.
2. 5ddefac5d (behaviour, bytes identical on 12 entries): Signage upload check `!msg.player.IsAdmin`.
3. d8de3b2ad (behaviour): base::flags::set/set_local through StartSetFlags/SetFlagLocal (OnFlagsChanged,
   InvalidateNetworkCache). A/B: coverage.json + 2 ours.jsonl (Entities snapshot num). Traced: a puppet
   livestock animal's flag (`livestock/herd.rs::set_networked_flag`, set_local) now drops its cache, so
   the next snapshot goes ordered, as vanilla's SendNetworkUpdate's does (hurt-fire-s33 calf 36642 at
   76.3 s, sja2-firespread-s35 cow 12642 at 5.8 s match vanilla's tap).
4. 2b9540ff5 (pure, bench only): one invoker per shared tag (`vector::pick_invokers`: vanilla-method
   name, then lowest site); 200 shared tags; only vec-vendor#65 moved (skip → its known fail).

Open (not done; next agent)
- Skip-only core vectors (72 tags, not in data/): no invoker (`&self`/`Option<&T>` returns, setters),
  pre fields the bench can't set (`primaryMagazine.capacity`, `PlayerEyes.bodyRotation`, stall timers).
  Scenarios and probe specs stay (core-bag, core-eyes have no kept vectors).
- Capture gap: a child's vector doesn't record its parent node (PivotPoint/ServerWorldPosition on c1).
- Load gaps: buildingBlock.model/customColour, basePlayer.heldEntity, sleepingBag favourite/compass.
- `building::block::set_flag` (16 callers: decay, loot panel, hammer) skips OnFlagsChanged and the
  Restored/io mirrors (StartBeingDemolishable fails on it): move onto StartSetFlags, byte A/B.
- SetHealth → OnHealthChanged hit (13 overrides to check for base calls); GetMaxSpeed → EvaluateSwimming;
  OnPhysicsNeighbourChanged (vanilla records no nested HasPlayerFlag: Mono inlining, not ported).
- Pre-existing: a puppet animal's later snapshots to other connections go ordered where vanilla's are
  cached (sja2-firespread-s35 cow 5.9 s; same on master).
- TriggerParent sleep gate (TriggeredNoclip/HasMovedInLS/movement masks) not landed: exact needs a
  per-trigger LastTriggerWorldPos (a component on the host: byte check) and the trigger GameObject's
  own `transform.position` from truth; the box-centre / per-contact draft was dropped.
- ScriptableRef: blocked — vanilla's uses are null checks on ScriptableObjects; ours stores the data,
  not refs, so there is nothing to port it onto.

## Snapshot order to later connections (round 6, fix-snap-order)

Fixed in four pushes (step 1 29f0d7b41, step 2 d898cce4b, steps 3+4 see "Final model" below).
Ours' cache and SendEntityUpdates already matched vanilla; the cause was the animal puppet pins.
The first part below is the diagnosis as found.

Vanilla (26139947): `SendNetworkUpdate` invalidates the cache once, then queues every subscriber
(BaseNetworkable.cs:776-799). Every pair is classified before any is sent, with
`NeedsSerialization = !HasNetworkCache || !CanUseNetworkCache` (BasePlayer.cs:5222-5300). Chains
that need serialization go out ordered (`SendSnapshotsMain`), the rest from the cache with
`ordered: false` (BaseNetworkable.cs:743-745). `ToStreamForNetwork` refills the cache
(BaseNetworkable.cs:909-943). `UsePlayerUpdateJobs` 3 takes the non-parallel path
(BasePlayer.cs:4913-5013; `UseParallelSaves` needs at least 4). `entity/entity_updates.rs`,
`net_cache.rs` and `save.rs::send_asked_snapshot` do the same.

Cause (traced: `+rsf.trace` of `BaseNetworkable.InvalidateNetworkCache` with `stack = 6`, master
424f06b40, sja2-firespread-s35):
- The cow (12642) was invalidated at pt 5.2147, 5.2970 and 5.3009, each from
  `SendNetworkUpdate < ConnectedPlayersUpdate`. Those are the times of vanilla's three deliveries
  (c3 join 5.215 ordered, c2 5.297 cached, c1 5.301 cached).
- `tools/replay/src/animals.rs` turns every vanilla `Entities` of an animal, to any connection in
  the merged capture, into a track step with `group`. In `animal/puppet.rs::pose` each such step
  sets `NetworkDirty`, a full SendNetworkUpdate: it invalidates and queues all viewers. So one
  vanilla update fanned out to N viewers runs N SendNetworkUpdates in ours, and each later viewer
  gets an ordered copy.
- A step also runs after the flush it was delivered in: the pins' grid flush is at
  phase − SEND_LAG, and vanilla's send stamp is about 2 ms later. So ours delivers each step's
  update at the next flushes, one delivery late. In steady state (an animal re-sent every frame)
  that shift happens to cancel out.

Tried (patch `out/snap-order/drop-cached-steps.patch`, gitignored; base = master binary
out/bin/424f06b40…):
- Drop a cached (`num` uint.MaxValue) snapshot of an observed animal as a step. The cow now matches
  vanilla, except for one extra ordered c3 copy at 5.294 from the join step. The 2.797/2.801 and
  5.418/5.422 extras are gone.
- Measure: L1 distance between ours' and vanilla's per-(conn, entity) ordered/unordered counts over
  the window. Script `tools/snapcount.py --cmp <entry dir> <base run> <head run>`
  (`--ent ID`, `--t a b`). Results, base → head:

  | Variant | sja2-firespread-s35 | hurt-fire-s33 | deaths3-prevlives-s3 |
  |---|---|---|---|
  | drop | 1579 → 1816 | 1274 → 1478 | 365 → 305 |
  | 3 ms lead on snapshot steps | 1899 → 2123 | 1365 → 1605 | 731 → 575 |
  | lead + drop | 1918 → 1824 | 1408 → 1679 | 735 → 478 |

  Mixed on every variant. The dropped cached steps were compensating for the one-delivery shift
  (26292: ours' c3 at 19.042 turns unordered where vanilla's is ordered). Not pushed.
- Many moved entities (hurt-fire 12664, 28765) are sent on ours' own timeline (fire damage), not
  the pins'. Count distance on them is noise. Judge a fix on pin-driven animals only.

### Final model (accepted by the coordinator)

- Step 1: `capdiff::session::Pkt.conn` + `session::users` (conn → userid). Step 2: every snapshot
  step carries `viewer`, `cached` (`num == UNORDERED`) and `join` (`multi_pins::mark_join_snapshots`:
  inside that viewer's [Ready, FinishLoading]).
- Steps 3+4 (`animal/puppet.rs::step`): a pinned delivery is vanilla's `SendAsSnapshot` to its one
  viewer at its stamp. That covers queued updates, `SendNetworkUpdateImmediate`
  (BaseNetworkable.cs:802-826; LivestockAnimal.cs:1452, 4897) and subscription sends. Ordered:
  invalidate, then send. Cached: send unordered only if ours' cache is valid for that viewer
  (`NeedsSerialization`, BasePlayer.cs:5294-5301), else ordered, so the divergence shows.
  Pose only (no send) when: a join snapshot (ours' join fills SnapshotQueue); the pose's group
  switch put it in the viewer's SnapshotQueue (SwitchGroup → OnNetworkSubscribersEnter); or the
  viewer is not connected in ours (QueueUpdate: `if (!IsConnected) return;`, BasePlayer.cs:4869).
  NPC roots use the same path (`Event::Snap` dirties only when no delivery step shares its stamp).
- Gotcha: every NPC root's track repeated its animal pin's steps (all 27 entries, 100%). Stepped
  twice, each delivery went out twice. `puppet::init` drops the repeats.
- Server log at shutdown: `puppet deliveries: ordered … cached … (cached-but-serialized …)
  join-pose … queued-pose … unconnected … unknown-viewer … same-frame-as-flush …`. The last counts
  direct sends in a frame where ours also flushed that viewer (sja2: 1131 of 6451; they go out
  before the flush).

Rejected:
- Snapping steps to the pinned grid, with or without a tolerance: vanilla's residuals span ±62 ms.
- Skipping a delivery to a viewer ours has not yet subscribed to the group: it removed real
  deliveries where ours' subscriptions diverge (turret-hostile-s7 165 → 322). Reverted. The cost is
  ai8-herd 31029: ours subscribes 8 ms after vanilla, so it gets one direct copy plus ours'
  subscription copy.

Result (27 multi-connection and puppet entries; base = master 468753072, head = the push; wire
A/B via commit-built binaries; zero ceiling FAILs). The metric is the L1 distance to vanilla's
per-(conn, entity) ordered/unordered counts, with ours aligned per connection on its first snapshot.
The old window-mark alignment slid ai8-herd's tail 13.2 s past vanilla's end. Every entry dropped:
sja2-firespread-s35 1709 → 118, vehicles-ramupdate 5500 → 295, combat-kill-s3 4666 → 850,
herd2-puppetpose 3483 → 2826 (see below), livestock-herd 78 → 17,
ai8-herd 9 → 3. Ratcheted `max_differ`: combat6-fire-s28 80, physics-corpse-settle 60,
corpse2-ownerpair-s28 58, inv3-corpseuids-s8 32, vehicles-ramupdate 97.

herd2-puppetpose's 2857 unconnected deliveries are a server bug, not a replay-coverage gap. The
replay drives all three vanilla connections. Ours' antihack kicks rsfbot1 (userid
76561190000000001, ours ConnId 2) at 10.33 s with InsideTerrain violation 200. It was at y 3.42
with terrain at 4.40 (698.18, -677.63), right after the `rpc_leavetable` action (#31), where ours
already diverges: vanilla destroys vineswingmountable, ours destroys the player. Vanilla never kicks
it, so every later delivery to that viewer has no connection in ours. That connection carries 2765
of the remaining 2826 distance; the other two carry 25 and 36. Next: why ours' leave-table dismount
puts the player inside the terrain.

Round 7 (queued): the tap records the frame (`f`) only on client packets (0 of 65k–138k server
sends). With a server-send frame field plus recaptures, pin each delivery to its exact frame and
retire the stamp-time direct send.

Gotcha: `out/regress` prunes other runs to the newest 3. Copy run dirs before comparing.

Files read: BasePlayer.cs:4885-5101 (gather/batch paths), 5198-5350 (SendEntitySnapshots);
BaseNetworkable.cs:711-830, 900-966; LivestockAnimal.cs:4655-4762 (SetNetworkedFlag →
StartSetFlags(SendNetworkUpdate)); rsf-server entity/admission.rs:1-205, entity_updates.rs,
net_cache.rs, save.rs:183-232, animal/puppet.rs:100-289; tools/replay animals.rs, npcs.rs:90-200.

## Bench gaps (round 6, fix-bench-gaps)

Bench 1741/203/496/0 at the start → 1749/202/494/0 (pass/known/skip/fail).
Pushes: 5b241bf33, 4a2f0f907, 86986786e, 134e357cf, then the Task 2 redo with the dedupe and the
StartBeingDemolishable claim. Every push was byte A/B'd against a control; all identical apart from coverage.

Claims (41 in push 1, then):
- Hurt (3). Vectors recaptured after the probe-trace fix: a killed entity now resolves to its net id at flush
  (`probe::trace::note_killed`, so it no longer shows up as `"e<id>"`).
- `BaseCombatEntity.set_LastAttackedDir`. The component was folded into CombatState (wide A/B, 25 entries).
- `BaseCombatEntity`/`BaseNetworkable`/`DecayEntity.ResetState`, `DecayEntity.StartBeingDemolishable`.

Task 2. `block::set_flag` is gone. Starts go through `base::flags::set`, stops through `block::stop_flag`
(`set_local` + NetworkDirty).
- The extra packet in the first try came from the placement-window close being pinned twice:
  - `stream_pins.window_closes` is inferred from the next snapshot, so it's late (34257 at 104.33);
  - the clock pin `demolish_stop` sits at 74.79;
  - vanilla's probe has StopBeingDemolishable at load +69.57.
- `arm_window_closes` now skips a stream close when a recorded clock pin covers it.
- Vanilla sends no packet at the stop because SendNetworkUpdate queues subscribers only. Ours'
  admission does the same.

Open:
- Streams with no clock pins: clocks3-loot-s30's uid 32037 closes (flags 256/128 at 17.36) are stream-inferred.
  Its A and B streams are identical, but vanilla's only StopBeing in that window is for 35190, so the close is
  suspect. Recapture with the invoke probes rather than special-casing a change-only stream. building-demolish-s1,
  social2-demolish-s30 and build2-portal have no window closes.
- `BaseEntity.ResetState` is an untagged helper (`entity/networkable_port.rs`). Its TODO(exact) holes are
  parentEntity, ResetSyncVars and _spawnable. Claim it once those are filled.
- HasBrain is read-only: false for players and non-brain prefabs. NPC brain hosts aren't modelled.
- Load gaps (still skip): basePlayer.heldEntity, buildingBlock model/colour, SleepingBag favourite/compass
  (saved::Disk), IsBuildingBlockedBy*, gestures, radiationLevel.
