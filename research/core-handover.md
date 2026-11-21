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
