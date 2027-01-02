# truth — in-server data extractor

The java-truth pattern. A Harmony mod (`tools/truth/`) runs
inside a vanilla RustDedicated after the world loads and dumps the game's own runtime data to
JSON. Run it with `[SERVER_DIR=<install>] tools/truth-run.sh` (`task truth`). Output goes to
`out/truth/<steam buildid>/`, which is gitignored because it is game data.

## Runner (`tools/truth-run.sh`)

`DEST=<dir>` writes the dump elsewhere than `out/truth/<build>/`. Agents always stage (`out/truth-stage/<you>/`);
main installs (docs/net/replay/MERGING.md § Truth installs). `SEED=`/`SIZE=` (default 1/1000) and `RSF_TRUTH_ONLY=a,b`
(only those dumpers, no watch: e.g. `radiation` on the bigmap world, 2026/2000). A `<stem>.<size>.<seed>.json` file is
per world: `truth::per_world::require` panics when the dump covers the loaded world (its monuments file exists) but lacks that file, unless the server works it out (`per_world::derivable`).
At startup `per_world::warn_missing` names every file of `per_world::FILES` the loaded map has no copy of, and what is lacking in play.

1. Refuses to start if a RustDedicated from the same exe path is already running.
2. Reads the build id from `BUILD.txt` or the Steam `appmanifest_258550.acf` (`tools/vanilla-lib.sh`).
3. Builds `RsfTruth.csproj` against that install's Managed DLLs, into `out/truth-bin/<build>/`.
   The mod binds to game members directly, so it is built separately for each install.
4. Deploys `HarmonyMods/RsfTruth.dll` and boots the server with:
   - identity `rsf-truth`
   - ports 28935 (game), 28936 (rcon), 28937 (query)
   - `+server.worldsize 1000 +server.seed 1 +server.encryption 0`
   - environment `RSF_TRUTH=1` and `RSF_TRUTH_BUILD=<build>`
5. Waits for `HarmonyMods/rsf-truth/manifest.json`, kills the server and copies the dump plus
   `server.log`.
6. Always runs a cleanup on exit that removes the DLL, the dump dir and `server/rsf-truth`.

Without `RSF_TRUTH=1` the mod does nothing, so a DLL left behind by accident is harmless.

## Trigger

There is a postfix on `ServerMgr.Update`, the same hook the bridge uses. It fires once, on the
first frame where both of these hold:

- `Rust.Application.isServerStarted` is true. It is set at the end of `Bootstrap.StartServer`
  (`Assembly-CSharp/Bootstrap.cs:589`, after `serverMgr.OpenConnection()` and the
  "Server startup complete" line).
- `Rust.Application.isLoading` is false. It is cleared at the end of
  `Bootstrap.DedicatedServerStartup` (`Bootstrap.cs:382`).

The dump runs on the main thread and takes about 3 s. Each dumper is wrapped separately: a
failure is recorded under `manifest.errors` and the other dumpers still run. Nothing throws into
game code.

## Files

| file | source (decompile `out/decomp/25902425/src/`) | records |
|---|---|---|
| `items.json` | `ItemManager.itemList` (`Assembly-CSharp/ItemManager.cs:43`), sorted by itemid; `itemListIndex` is the item's place in `itemList` (bundle load order), which lists built by scanning it follow (`FishLookup.BaitItems`: a fishing rod's `allowedItems`; dumps since 2026-11-05). All serializable `ItemDefinition` fields (displayName → English). `components` holds every MonoBehaviour on the item (ItemMods, `ItemModProjectile`, `ItemModDeployable`, …). `heldEntity` is the `HeldEntity` on `ItemModEntity.entityPrefab`, i.e. weapon stats (BaseProjectile: magazine, recoil, aimCone, repeatDelay…). `projectile` is the `Projectile` on `ItemModProjectile.projectileObject`. `researchCost` comes from `ResearchTable.ScrapForResearch(ItemDefinition)` (`ResearchTable.cs:137`). | 1307 |
| `blueprints.json` | `ItemManager.bpList`: the raw `ItemBlueprint` fields (ingredients, time, workbenchLevelRequired, scrap, overrides) plus `effectiveCraftTime` = `GetCraftTime()`, `effectiveWorkbenchLevel` and `researchCost`. Also `ItemManager.defaultBlueprints`, and `itemBlueprints`: the non-`userCraftable` `ItemDefinition.Blueprint`s bpList leaves out (components; repair's StripComponentRepairCost reads them). | 662 |
| `building.json` | `grades`: every loaded `BuildingGrade` asset. `constructions`: `PrefabAttribute.server.Find<Construction>(prefabID)` for each manifest entity. Each grade carries `maxHealth`, `CostToBuild()`, the protection ref and the skin. `sockets` holds every `Socket_Base` with its local/world transform. `isBuildingBlock` marks the 33 building blocks; the rest are deployables. | 585 |
| `decay.json` | `Decay` subclasses and the `Upkeep` PrefabAttribute for each entity prefab. Decay times and upkeep brackets are convars (`decay.*`, `ConVar.Decay`). | 383 |
| `stringpool.json` | The live `StringPool.toString` table (private; `StringPool.cs:7`). `byId` is a list of `[id, string]` pairs sorted by id; `byName` maps string → id. Also includes `GameManifest.CRC`. | 42107 |
| `prefabs.json` | `GameManifest.Current`: `prefabProperties` (name/guid/hash/pool), `guidPaths`, `entities`, `effectCategories`. | 17318 |
| `entities.json` | One entry per manifest entity: path, prefabID, root `BaseEntity` type, type chain, and the fields declared below `BaseEntity` (depth 3, lists capped at 64). Asset refs are `Type:name`, except `RecoilProperties` and `WaterCatcherCollectRate`, which are inlined (`$type`, `$name` plus their fields). | 2408 |
| `scriptables.json` | `ScriptableDump.cs`: every ScriptableObject (not ItemDefinition) an entities.json field references, keyed by that `Type:name`, fields expanded (depth 4), e.g. VendingMachine `predictionConfig` → `DeliveryDroneConfig:CobaltDeliveryDroneConfig`. Plus every `Recipe` of a `RecipeList`, `GestureCollection.Instance` and its `GestureConfig`s with their dlcItem/inventoryItem, and `FishLookup` (its `FallbackFish`). A cut list or unreadable field fails the run. | 1290 |
| `convars.json` | `ConsoleSystem.Index.All` (`Facepunch.Console/ConsoleSystem.cs:752`, filled from `ConsoleGen.All` in `Bootstrap.Init_Tier0`). Each entry has flags, help, `defaultValue` (static initializer captured in `Index.Initialize`), `defaultOverride` (the attribute `Default` that `Index.Reset` applies), `current` (this run, so it includes the command line) and `type`/`source`. `type` and `source` are joined by reflection to the `[ServerVar]` member, keyed by factory name, or by the lowercased class name when a class has no `[Factory]`. | 2424 |
| `damagetypes.json` | `Rust.DamageType` enum. | 29 |
| `protection.json` | Every loaded `ProtectionProperties`, with `amounts` keyed by DamageType. | 145 |
| `loot.json` | Every entity prefab field of type `LootSpawn` or `LootSpawnSlot[]` (LootContainer, NPC corpses, crates), with the LootSpawn tree inlined, plus the LootContainer refresh/scrap settings. | 142 |
| `unsaved.json` | Not the mod's: `rsf-assets-scan --unsaved` (tools/bake-all.sh) — the entity prefabs whose `BaseEntity.enableSaving` is off in the bundles, lowercase paths. Read by `truth::load` (optional; docs/server/PERSISTENCE.md). | — |
| `cui.json` | Not the mod's: `rsre xref <build> strings TestPanel7766 --json` — the string literals of the `cui.*` test commands. Read by `conn::cui` (optional: without it they send nothing). | 3 |
| `spawns.json` | `SpawnHandler.SpawnPopulations` and `ConvarSpawnPopulations` (`SpawnHandler.cs:67,81`). | 114 |
| `missions.json` | `MissionManifest.missionList`: each `BaseMission`'s fields (`$id`, shortname, `requiredGameModeTags`, `positionGenerators`, …) with its objectives expanded (`$objectives`, typed); `providers`: each `IMissionProvider` entity prefab's `GetAllMissions()` ids in order; `missionsenabled`; the active game mode's tags and blocked missions. Read by `truth::missions` (optional; it skips the `TutorialNPC` provider, as the valid-state queue does). 26139947: 12 provider prefabs, no active game mode. | 44 |
| `positiongenerators.json` | `generators`: each `WorldPositionGenerator` asset a mission's `positionGenerators` name (`$name`), with its fields (`Filter`, `FilterCutoff`, `aboveWater`, slope and sphere checks). Written with `missions.json`; read by `truth::position_generators` (optional: without it such a mission counts as valid and draws nothing). | 4 |
| `components.json` | Per entity prefab: `bounds`, `networkRange`, `impactEffect` (BaseEntity fields entities.json leaves out), `ResourceDispenser` / `Spawnable` / `NPCNetworking` components (an `EntityComponentBase` also carries `$componentIndex`, its index in `BaseEntity.Components`: the tap's `_components.<i>`; dumps since 2026-11-23), `DecorComponent` / `TreeMarkerData` / `StagedDestructionEntityInfo` attributes, an `OreHotSpot`'s SphereColliders; a mountable's `MountPoints` (`mountAnchor`, `eyePositionOverride`, `eyeCenterOverride` poses, `dismountPositions`; a MotorRowboat's `stationaryDismounts`) and every `TriggerHurtNotChild` with its colliders (`VehicleDump.cs`), in prefab space — `$active` is the pooled template's (false under `ServerOnly`), not the instance's; `$inactiveSelf` names the nodes from the trigger up whose own `activeSelf` is off; a BallistaGun's (Cannon, Mortar) `BallistaNodes` (`BallistaDump.cs`: every Transform field as a path into `nodes`, the root→node chains with local TRS; `dismountPositions` as paths; `areaChecks`; `playerServerCollider` with `localCenter`/`layer`; parsed by `truth::ballista_nodes`); node poses (prefab space + local TRS) `BalloonNodes` (`groundSample`, `engineHeight`, `buoyancyPoint`), `MLRSNodes` (`hRotator`, `vRotator`, `firingPoint`), `RamNodes` (`damagePoint`), `CatapultNodes` (`muzzle`), `SiegeExplosiveNodes` (`ExplosionSpawnPoint`); a balloon equipment's `HealthThresholds` (`HealthThresholdToggle.entries`: `disableAtHealthFraction`, `side`); every other `TriggerBase` (`TriggerDump.cs`: fields, `$path`, `$inactiveSelf`, `$enabled`, `$interestLayers`, `$colliders`, and since truthdata4 `$layer`, `$position`/`$rotation`/`$lossyScale`; `truth::triggers` resolves an entity's `targetTrigger`/`myTrigger`/`motionTrigger`/`DescendingHurtTrigger` to its record (`PrefabInfo::trigger_ref`) and fails the load when one is missing; `$active` is always false, the stored root being inactive; `Components::triggers`, e.g. a constructable's `PlayerDetectionTrigger`); every `EntityFlag_Toggle` (`FlagToggleDump.cs`: fields, `$path`, `$inactiveSelf`, `$enabled`, `$onFlagEnabled`/`$onFlagDisabled` = the persistent calls with target path, type, method, mode and argument); every `Rigidbody` (`$path`, isKinematic, detectCollisions, `$active`; since truthdata7 mass, drag, angularDrag, maxAngularVelocity, sleepThreshold, centerOfMass, inertiaTensor as bits, useGravity, interpolation, collisionDetectionMode, constraints, the automatic flags and solver iterations; a car prefab's root `mass` equals carbodies.json `rigidbodyMass`, checked by `tests/server/unit/vehicle_conditionals_body_data.rs`, so car code reads carbodies.json); plus `ResourceGatherItemConfig`; `$rootScale` per prefab (since truthdata6). **Scale:** every prefab-space position and centre is root-local (the root's `localScale` is divided out) and rotations are root-relative, but every `lossyScale` includes the root's scale: world = host pos + host rot · (S ⊙ p), sizes × lossyScale ÷ `$rootScale` ⊙ S, S = the host root's runtime localScale; BaseNetworkable/BaseEntity's own `globalNetworkBehavior` (enum value), `globalBuildingBlock`, `HasBrain` (false on every prefab: runtime-set), parsed into `PrefabInfo` (`truth::components`). | 2408 |
| `gen2.json` | `Gen2Dump.cs`: per Gen2 FSM prefab its FSM/senses/agent/encounter/blackboard/`rootMotionPlayer` (`rootBoneLocalZOffset`: -1.14 on Crocodile, else 0; `ai-gen2-init` copies it as `AnimPlayer.*`) fields and the `AnimationClip`s they reach (`clips`: length, frameRate); `Gen2RootMotion.cs`: per prefab `rootMotionRefs` (FSM field path → `RootMotionData` name) and the shared `rootMotion` table (in-place clip name/length/frameRate, the x/y/z motion and yRotation curves' keys `[time, value, in, out, inWeight, outWeight, weightedMode]` + wrap modes); `teams`: every NPCTeam asset by name (loaded, plus those a SenseComponent's team reaches), its serialized fields (`players`/`attackers` stance names, `attacks`/`fears` as `NPCTeam:<name>` in source order). `ai-gen2-fill` (rsf-ai bin) derives data/ai/livestock-<build>.jsonl's `<field>.inPlaceAnimation.*`, curve key counts and `Senses.team.*` from it, and the agent's `desiredSwimDepth.DefaultValue` there and in data/ai/prefabs-<build>.jsonl's agent tick records. `RSF_TRUTH_ONLY=gen2`. | 27 |
| `shore.<size>.<seed>.bin` | `ShoreDump.cs`: `TerrainTexturing`'s mainland and deep-sea `ShoreData` (distances, vectors, map size, scale, position) and `DeepSeaManager.DeepSeaBounds`, little-endian (layout in the file's doc comment). Per world: dump with the world's `SEED`/`SIZE` (`RSF_TRUTH_ONLY=shore`). The deep-sea map holds defaults (no deep sea open at boot). Read by `rsf_vehicle::shore`. | 262144 |
| `safezones.<size>.<seed>.json` | `SafeZoneDump.cs`: `TriggerSafeZone.allSafeZones` in list order, each trigger collider's `bounds.center` and `GetRadius(localScale)` as float bits. Per world (`RSF_TRUTH_ONLY=safezones`, `SEED`/`SIZE`). Read by `world::safe_zones` (MLRS targeting). | 2 (1000/12345, 2000/2026) |
| `monuments.<size>.<seed>.json` | `MonumentDump.cs`: `TerrainMeta.Path.Monuments` in list order (root, path, pose, `positionBits`, bounds, type, tier, safe zone, `allowPatrolHeliCrash`, display phrase, live `shouldDisplayOnMap`). The run also writes `monuments.json`, the same records; the installed one is a merge by root over worlds (1000/12345 + 2000/2026), read only by root (`world::monuments`). List-order readers (heli/CH47 `HeliData`, plugin host `TerrainMeta.Path`) need the per-world file. `RSF_TRUTH_ONLY=monuments`. | 8 (1000/12345), 41 (2000/2026) |
| `validbounds.<size>.<seed>.json` | `WorldBoundsDump.cs`: `ValidBounds.worldBounds` (center/extents, bits; on `system/shared.prefab`: extents 4000 on every dumped world, 4000 m ones too) and `TutorialIsland.TutorialBoundsSize`. `RSF_TRUTH_ONLY=validbounds`; a copy named `validbounds.json` serves any map without its own. Read by `truth::world_bounds::ValidBoundsData`. | 1 |
| `monumenttags.<size>.<seed>.json` | `WorldBoundsDump.cs`: `TerrainMeta.Path.Monuments` in list order (`transform.position` bits, FindClosest's input) and `PreventBuildingMonumentTag.All`: position, `autoFindMonument`, `attached` (the field at dump time) and `closest` (vanilla's `FindClosest`), as list indexes; each monument's `displayPhrase` (`displayToken`/`displayEnglish`). `RSF_TRUTH_ONLY=monumenttags`. Read by `truth::world_bounds::MonumentTags`. | 66 (1000/12345) |
| `spawnpoints.<size>.<seed>.json` | `SpawnPointDump.cs`: `BaseSpawnPoint.spawnPoints` (typed points; OnDisable removes, OnEnable appends) per type in list order, fields and world pose (bits): `boot` at `SpawnMapEntities`' prefix (before InitialSpawn), `now` at dump. 2000/2026: 21 Motorbike (VehicleSpawnPoint), no Tugboat/Bicycle; 1000/12345: none. `RSF_TRUTH_ONLY=spawnpoints`. Read by `truth::spawn_points`. | 21 (2000/2026) |
| `envvolumes.<size>.<seed>.json` | `EnvVolumeDump.cs`: every `EnvironmentVolume` in the world (scene and spawned entities, inactive too), sorted by `$place`: Type/NetworkType, Center/Size, IsDynamic, layer, trigger collider (`EnvironmentManager.Check`'s overlap target), world pose, `$entity`. `RSF_TRUTH_ONLY=envvolumes`. Read by `truth::env_volumes::EnvVolumes`. | 1297 (2000/2026), 507 (1000/12345) |
| `envvolumes.json` | `EnvVolumeDump.cs`: the same per entity prefab, root-relative (`collider` null = Awake adds the box). `RSF_TRUTH_ONLY=envvolumeprefabs`. Read by `truth::env_volumes::EnvVolumePrefabs`. | 36 |
| `colorswap.json` | `ColorSwapDump.cs`: `EntityColorSwapLookup` datasets (identifier, clientConVar, entry names) and entity rows (prefab, prefabID, dataset) in serialized order. `RSF_TRUTH_ONLY=colorswap`. Read by `truth::color_swap::ColorSwapLookup`. | 4 |
| `convexhulls.json` | `ConvexHullDump.cs`: `hulls` per convex MeshCollider mesh on a modular car, vanilla's cooked `Gu::ConvexHullData` (AABB, COM, edges, internal, vertices, polygons, vertexData8, getMassInformation) plus the readable source vertices; `cars`: three chassis built with `2module_fuel_tank` (Rigidbody mass frame, raw actor mass state, tools/tap `PxShapes.Record` shapes). `RSF_TRUTH_ONLY=convexhulls`. Read by `truth::convex_hulls`; checked by rsf-physx `convex-cook` (PhysX 4.1.2 cooker, bit-exact, and the mass port on the cars). | 1 |
| `basefields.json` | `BaseFieldDump.cs`: per entity prefab the serialized fields `BaseNetworkable`/`BaseEntity` declare (`enableSaving`, `syncPosition`, `flags`, `globalBroadcast`, `networkRange`, …), which entities.json `fields` leave out (Ser stops at BaseEntity). `enableSaving` agrees with unsaved.json on all 334 unsaved prefabs. `RSF_TRUTH_ONLY=basefields`. Not read by the server: `Prefabs::sync_position` comes from components.json. | 2412 |
| `fieldposes.json` | `BaseFieldDump.cs`: per entity prefab every serialized Component- or GameObject-typed (since truthdata7: as its Transform) field (and array element) of its own types: target path, `activeSelf`, root-relative position/rotation and lossy scale (bits), the target's collider (or its GameObject's first: a `PlayerDetectionTrigger`'s sphere) as `collider` + center/size or radius/height/direction; references outside the prefab left out (`TrainEngine.engineWorldCol`, `MicrophoneStand.IOSubEntitySpawnPos`, `WaterPump.WaterResourceLocation` = the root). `RSF_TRUTH_ONLY=fieldposes`. Read by `truth::field_poses::FieldPoses`. | 1556 |
| `clothingmovement.json` | `ClothingMovementDump.cs`: every `ClothingMovementProperties` an `ItemModWearable` references (`speedReduction`, `waterSpeedBonus`), keyed as items.json's `movementProperties` (`ClothingMovementProperties:<name>`). `RSF_TRUTH_ONLY=clothingmovement`. Read by `truth::clothing_movement::ClothingMovements`. | 4 |
| `buoyancy.json` | `BuoyancyDump.cs`: per entity prefab and item world model, every `Buoyancy` (fields as f32 hex, `waterImpacts` resource paths, `rigidBody` path, private `pointData` as stored, `points` in order, each with `$siblings`, its GetSiblingIndex chain from the root: their pre-order is `BuoyancyPoint.Start`'s, i.e. the `randomOffset` draw order) and every `PaddlingPool` (water heights, `alignWaterUp`, its `WaterVolume`'s `waterEnabled`/bounds and `activeAtInstantiate`). `RSF_TRUTH_ONLY=buoyancy`. No reader yet (fix-thrown). | 33 |
| `instruments.json` | `InstrumentDump.cs`: per entity prefab with an `InstrumentKeyController` (`prefabID`), each controller's `Bindings` asset and `NotePlayedStatName`, and the `KeyController` its `InstrumentTool`/`StaticInstrument` names. `RSF_TRUTH_ONLY=instruments`. For `InstrumentKeyController.ProcessServerPlayedNote` (fix-lifestats). | 18 |
| `destroyoutsidemonument.json` | `DestroyOutsideDump.cs`: per entity prefab with a `DestroyOutsideMonument` (`prefabID`), each component's node path, `enabled`, `active`, `checkEvery` (f32 bits) and `baseCombatEntity` path. `RSF_TRUTH_ONLY=destroyoutside`. Read by `truth::destroy_outside`. | see file |
| `prefabcomps.json` | `PrefabCompDump.cs`: per entity prefab `entityComponents` (`BaseEntity.Components`) and `onParentSpawning` (`IOnParentSpawning`, which every BaseEntity is), in `GetComponentsInChildren(true)` order with path and `active` (every node below the root `activeSelf`: `BroadcastOnParentSpawning` skips the rest). Read by `truth::prefab_comps`. | 2412 |
| `mapprefabs.json` | `MapPrefabDump.cs` (`RSF_TRUTH_ONLY=mapprefabs`, on a generated world): each map prefab's nested entities before they are placed (chain, flags, wires by index, shop, slots) and its `SceneToPrefabSpawner`s. Read by `entity::map_prefabs` on a map without `mapspawn`/`mapentities` files. | 470 |
| `mapscene.json` | `MapSceneDump.cs` (`RSF_TRUTH_ONLY=mapscene`, on a generated world): each map prefab's spawn groups, individual spawners, puzzle resets and their objects, boat spawners, wake zones, radiation, safe zones, monuments, registry spawn points, power-line spawns before they are placed; the `npcs` and `dwellings` of all of them. Read by `spawn_group::map_scene` on a map without a `spawngroups` file; the last five by `world::scene_files` on a map without their own `<stem>.<size>.<seed>.json`. | 209 |
| `mapdoors.<size>.<seed>.json` | `MapDoorDump.cs` (only when named in `RSF_TRUTH_ONLY`): map entities with an Animator, their pose when placed and when `SpawnMapEntities` starts. For `tests/map_prefabs.rs` (`RSF_MAPDOORS`). | 329 |
| `ziplineprefabs.json`, `ziplines.<size>.<seed>.json` | `ZiplineDump.cs`: the `ZiplineTarget`s of each entity and map prefab (read by `vehicle::zipline::targets`); the loaded world's targets and launch points with their lines (tests only). Dump the prefabs on a generated world, without `MAP=`: a cached `.map` loads only its own asset scenes, the other map prefabs land in `failed`. | 30 |
| `prefabattributes.json` | `PrefabCompDump.cs`: `PrefabAttribute.server`'s library after loading every entity prefab: per prefabID the lists keyed by indexed type in Add order (`Library.Find(id).Find<T>()`), each attribute's PreProcess pose (`$local*`, `$world*`, `$hierachyName`) and fields. ~38 MB. Read by `truth::prefab_attributes`. | 1876 |
| `unitymath.json` | `MathOracle.cs`: Unity's Quaternion/Vector3/Mathf/Transform ops and BallistaGun's ClampPitch/ClampYaw/TryGetAppliedAimDir on deterministic inputs, rows of f32 bits. Copy to `crates/rsf-unity/src/unity_math_cal.json` (rsf-unity's bit-exact tests). | ~11k |
| `unitymath_icalls.json` | `MathIcalls.cs`: each Quaternion/Vector3/Transform/Mathf/Matrix4x4 and Rigidbody/WheelCollider/Collider/Physics internal call's offset in UnityPlayer.so (stripped), for `objdump -d --start-address`; `RSF_TRUTH_PEEK=<hex,…>` adds the pointers those .bss slots hold once booted (`peek`: the physics dispatch, research/vehicles/car-sim.md). | ~80 |
| `children.json` | Every entity prefab spawned as `entity.spawn` does (ConVar.Entity.svspawn) and killed in the same frame: the entities its spawn created (prefab, parent index + bone, pose, group, `enableSaving`, prefab-nested, disk save hex, died with the root: read for every child before survivors are killed, as an elevator's kill takes its lift). Water piles (ghost ships) spawn at sea: on land they kill themselves. `childrenempty.json` lists the roots that were gone after `Spawn` or made nothing. Runs last; docs/server/CHILDREN.md. | 361 |
| `radiation.<size>.<seed>.json` | `RadiationDump.cs`: every `TriggerRadiation` — `prefabs` (entity/autospawn prefabs that load through FindPrefab, prefab space; monuments do not, see `failed`) and `scene` (the loaded world's, with `$root`, root pose and `$rootLocalPosition/Rotation`). `RSF_TRUTH_ONLY=radiation`. Parsed by `truth::radiation` (scene triggers keyed by monument path), loaded by `metabolism::radiation::load`. | 64 scene (2000/2026), 27 (1000/12345) |
| `doornav`, `indnav`, `modvol`, `mapentities`, `mapspawn`, `powerlinespawns` `.<size>.<seed>.json` | Per-world dumps of `DoorNavDump`, `IndNavDump`, `ModVolDump`, `MapEntityDump`, `MapSpawnDump`, `PowergridDump` (fields: their doc comments). Runtime state at dump time (door Open flags, random-spawn crates in modvol, mission NPC health, net ids) differs between boots of one world. | |
| `monumenttriggers.json` | `MonumentTriggerDump.cs`: every `TriggerBase` of each autospawn prefab (monuments, tunnels, labs, substations; not clutter/decor/resource/collectable), nested prefab instances included, as TriggerDump records in prefab space (`$path`, `$layer`, `$position`/`$rotation`/`$lossyScale`, colliders; scale rule and `$rootScale` per prefab as components.json) plus `$entity` (the entity prefab it sits under; those are components.json's too). World placement × these = world triggers (rsf-map's prefab list); loaded as `truth::triggers::MonumentTriggers` by prefab id. Selecting it skips WorldSetup's post-generation bundle unload so every monument loads through FindPrefab (`failed` lists any that don't); that also changes what the run's other dumpers can load, so dump it alone (`RSF_TRUTH_ONLY=monumenttriggers`, any world). | 127 |
| `monumentzones.json` | `MonumentZoneDump.cs`: the `AIInformationZone`s of the same prefabs with their move/cover points, paths and grid, on each prefab's transform tree (local poses), and its `DungeonBaseInfo`/`DungeonBaseLink` nodes. Required by `truth::load` (`truth::monument_zones`); `npc/brain/world_zones.rs` places it by the map's prefab list. Dump it alone (`RSF_TRUTH_ONLY=monumentzones`), on any world generated fresh: with `SAVE=` or `MAP=` only that map's asset scenes load and the rest are `failed`. | 85 |
| `plants.json` | `PlantDump.cs`: every `GrowableEntity` prefab (`prefabs`: path → prefabID, properties name, source item) and each `PlantProperties` (`properties`, genes inlined, `$curveModes`); `heatSources` (GrowableHeatSource per prefab) and `staticPlanters` (PlanterBoxStatic female sockets). Read by `rsf_farm::props::Plants`, loaded by `farming::install` (optional: farming off without it). | 14 |
| `tod.json` | `TodDump.cs`: `TOD_Sky.World` latitude/longitude/UTC, the dome's world pose, and `UpdateCelestials` run over 3 dates × 96 hours (zenith, azimuth, LerpValue, IsNight, sun world position; hex floats). Read by `metabolism::sun` (optional: no night, sun overhead). | 288 |
| `skinnables.json` | `SkinnableDump.cs`: `Skinnable.All` (Rust.Workshop; Name, ItemName, entity/viewmodel prefab names, mesh paths, Category, workshop view fields, Groups as name/size/material name) and `approvedCount` (`Rust.Workshop.Approved.All.Count`). Read by the plugin host (`RsfHost/Skinnables.cs`). | 166 |
| `bones.json` | `BoneDump.cs`: each entity prefab with a `Model` (not the server player): its `boneNames`/`boneTransforms` with StringPool hash, the model transform and `rootBone`, and a bone's `ReparentToTargetBone` target, all in prefab-root space (rest poses); per bone its non-trigger colliders (`DoorPoseDump` keys: `FindBoneID` names the bone for them) and, on a Door, `closedRoot`/`busyRoot` (under a collider root). Input to `physics:bake --bones` (`.bone` sidecar). Read by `truth::bones` on a plugin's first SetParent onto a bone (optional: a bone is the root). | 642 |
| `doorposes.json` | `DoorPoseDump.cs`: each Door prefab spawned at the origin, its animator snapped (`UpdateAnimationParameters(true)`) closed, open and, with `canReverseOpen`, reversed (`Reserved1`), and loaded Open (`isLoadingSave` Spawn + PostServerLoad) after `Door.ClearNavGateCache` (`loadedFirst`) and again (`loadedCached`); per non-trigger collider its path, the bake's key (`names`: `[name, earlier same-named siblings, all same-named siblings]` per level; `ordinal` among its colliders), layer, shape and per state `enabled` + the local TRS chain. Input to `task physics:bake` (`DOOR_POSES`; the `.door` sidecar's poses, docs/physics/SEMANTICS.md § Door collider groups). `RSF_TRUTH_ONLY=doorposes`. | 80 |
| `doorsweeps.json` | `DoorSweepDump.cs`: each Door prefab's animator run live through each swing (open, close, reverse): snapped to the start state, the flags set and `UpdateAnimationParameters(false)`, then `Animator.Update(dt)` (`dt` = 1/30 s) per sample until the moving colliders rest at the end snap (bit-exact) or stop changing for 3 s (≤ 630). Per moving non-trigger collider a `DoorPoseDump` record with states `<sweep>@<k>`; `samples` per sweep. ~73 MB. Input to `physics:bake --door-sweeps` (`DOOR_SWEEPS`; the `.dswp` sidecar, docs/physics/SEMANTICS.md § Door sweeps). `RSF_TRUTH_ONLY=doorsweeps`. | 80 |
| `targetposes.json` | `TargetPoseDump.cs`: each ReactiveTarget prefab spawned at the origin, `SetCollidersUpright` and `SetCollidersKnockedDown`; its type, prefabID, `movableRoot` path and per non-trigger collider a `DoorPoseDump` record with states `upright`/`knocked`. Input to `physics:bake --target-poses` (`TARGET_POSES`; the `.targ` sidecar, docs/physics/SEMANTICS.md § Reactive target poses). `RSF_TRUTH_ONLY=targetposes`. | 2 |
| `doorpush.json` | `DoorPushDump.cs` (`RSF_TRUTH_ONLY=doorpush`, over frames, 45 s; in a full run before the watch): each Door prefab opened, and opened then closed; push-box doors also interrupted at 0.25/0.5/0.75 of the clip as `Door.OnObjects` does. Per run the changed frames (flags, each box's active/enabled/world bits/chain) and the animator's layer-0 states (length, speed, normalizedTime, transitions); per prefab the boxes' path, layer, interestLayers, colliders. A probe, not read by code. | 80 |
| `doorclips.json` | `DoorPushTables.cs`, same run: per Door prefab the length of the one state that played while `Busy` in the uninterrupted open/close (`open`, `close`; a side left out keeps the anim length). Read by `truth::door_clips` (the `Busy` end, docs/server/BASE.md § Doors). | 80 |
| `doorboxes.json` | `DoorPushTables.cs`, same run: per push-box door each box's BoxCollider, interestLayers and its pose under the door root sampled by normalizedTime (0.05..0.85, ≥ 0.01 apart) over the open and the close. Read by `truth::door_boxes` (`base::door_push`). | 31 |
| `liftclips.json` | `LiftDump.cs` (`RSF_TRUTH_ONLY=liftclips`, over frames, 60 s): each `Lift` prefab sent up once until it is down again: per way the clip's length and the trigger bone's pose by normalizedTime (f32 bits, every 0.05 s), the cabin trigger's box, `resetDelay`. Read by `truth::lift_clips` (`base::lift`). | 3 |
| `doorsettle.json` | `DoorSettleDump.cs` (`RSF_TRUTH_ONLY=doorsettle`, over frames): each Door prefab loaded Open, then spawned shut, plus door 1645's saved pose; per collider its chain and world transform as f32 bits right after, at frame 3 and after 2.5 s. A probe for door pose questions (docs/physics/SEMANTICS.md § Door poses), not read by code. | 162 |
| `carlift.json` | `rsf-assets-scan --lift <ModularCarGarage prefab> --lift-out <file>` (from the install's bundles, no server): `liftMoveTime`, the LiftUp clip's length and rotation keys, and the joint chains down to `vehicleLift`, `vehicleLiftPos` and `occupantTrigger` (its box and interestLayers). Read by `truth::car_lift` (optional: without it a lift has no occupant). | 1 |
| `npczones.json` | Not the mod's: `rsf-assets-scan --npc-zones <file>` (tools/bake-all.sh): every prefab's own `NpcZone`s in hierarchy order, the transforms from the prefab's root down and the bounds. Read by `truth::npc_zones` (required). | 9 |
| `npcshooting.json` | `rsf-assets-scan --npc-shooting <file>` (tools/bake-all.sh): each `NpcShootingComponent`'s private `damageModifier` and `offset` (its gun is spawngroups.json `weapon`). Read by `npc::sci2::fields` (without it ScientistNPC2s neither see nor shoot, and the log says so). | 3 |
| `spawnerpaths.json` | `rsf-assets-scan --spawner-paths <file>` (tools/bake-all.sh): which `AIMovePointPath` each map prefab's `NPCSpawner.Path` refers to, as names below the root; spawners sharing a place in hierarchy order. Read by `spawn_group::spawner_paths` (optional: without it a path name used twice in a monument gives no path). | 10 |
| `cargoprefabs.json` | `rsf-assets-scan --cargo-prefabs <file>` (tools/bake-all.sh): each map prefab's harbor path (`CargoNotifier.cargoPath`'s nodes) and FerryAvoid spheres, chains below the root as f32 bits. Read by `events::cargo::of_map` on a map without its own `cargo` file, with `cargoship.json`. | 5 |
| `cargoship.json` | `CargoDump.cs` (`RSF_TRUTH_ONLY=cargo`, any map): the part of `cargo.<size>.<seed>.json` that is the ship's own. | 1 |
| `trainprefabs.json` | `rsf-assets-scan --train-prefabs <file>` (tools/bake-all.sh): each map prefab's `TrainTrackSpline`s (chains below the root, points and tangents as f32 bits, the biomes a `BiomeVisuals` shows it in), the curves they share by `dataIndex` (`WorldSplineSharedData`, from `resources.assets`) and each train car's bogie offsets. Read by `vehicle::engine::tracks_of_map` on a map without its own `trains` file. | 139 |
| `horse.json` | `HorseDump.cs`: RidableHorse's `startHealth` and `breeds` (each `HorseBreed`'s fields, in `breedIndex` order). Read by `truth::horse` (a breed's `MaxHealth` for decay; optional). | 10 |
| `traincars.json` | `TrainCarDump.cs` (`RSF_TRUTH_ONLY=traincars`): `HittableByTrains`' fields per prefab that carries one (f32 bits) and `TrainWagonLootData`'s options in index order. A train car's own fields are in entities.json. | 8 |
| `vines.json` | `VineDump.cs` (`RSF_TRUTH_ONLY=vines`): per VineSwingingTree prefab its `LaunchPoints` in index order: ranges, distance heights, `angle`, `vineSpawnOffset` (f32 bits), `useLevelDirection`, the vine's prefab, and the point's and its `VineArrivalPoints`' poses as in fieldposes.json. Not read yet (`VineSwingingTree.RefreshVineState`). | 3 |
| `layers.json` | `LayerDump.cs`: the layer collision matrix (`collides[i]` bit j unless `Physics.GetIgnoreLayerCollision(i, j)`) and `LayerMask.LayerToName` per layer. Read by `truth::layers` (required with combat data: thrown bodies' masks, the PhysX scene's layer filter). | 32 |
| `visgrid.json` | `VisGridDump.cs`: every `NetworkVisibilityGrid` object, its hierarchy `$path`, `$live` (Net.sv.visibility's provider) and serialized `fields`: the scene's values, not the class defaults (switchTolerance 16). `RSF_TRUTH_ONLY=visgrid`. Read by `truth::vis_grid` (optional: defaults are 26139947's). | 2 |
| `vehiclebodyflags.json` | `VehicleBodyDump.cs`: the same prefabs' Rigidbody constraints, interpolation, collision mode, gravity and velocity limits, as authored (`prefab`) and spawned (`live`), by child path (`""`: the root). No reader yet. | 54 |
| `vehiclebodies.json` | `VehicleBodyDump.cs`: per BaseMountable prefab with a Rigidbody (ModularCar: `carbodies.json`) its colliders (`CarBodyDump.Collider` records, `type` the vehicle class) and `live`: the root Rigidbody after `ServerInit` on a spawned instance (mass, centerOfMass, inertiaTensor(+Rotation), drags, sleepThreshold, maxAngularVelocity, solver iterations, isKinematic, automatic flags; f32 bits). Read by `vehicle::conditionals::ride_bodies` (research/vehicles/vehicle-bodies.md). | 54 |
| `legs.json` | `LegsDump.cs`: RidableHorse's `LegsAnimator` serialized fields (modules and leg presets inlined, Transforms as `{"$transform": path}`) and every Transform under the prefab (path, parent, local pose, activeSelf). Shipped as crates/rsf-vehicle/data/ridablehorse.json, read by `rsf_vehicle::legs::config`. | 1 |
| `watch.json` | A few prefabs (cupboards, woodbox, vending machine, repair bench) spawned on terrain and left 10 s: when each destroyed itself. The manifest waits for it. | 5 |
| `RandomUsernames.json` | Not the mod's: the run script copies the install's `StreamingAssets/RandomUsernames.json` (`Facepunch.RandomUsernames`, firstpass; a player corpse's `streamerName`). Read by `truth::usernames` (optional). | 5163 |
| `LivestockNames*.json` | Not the mod's: the run script copies the install's `StreamingAssets/LivestockNames*.json` (`LivestockNames.ReadPack`'s name packs, en + 7 locales). Never commit them. | 8 files |
| `livestockspecials.json` | `LivestockDump.cs`: `LivestockSpecialTable.Instance`'s fields (`Entries`, `Crosses`), `present: false` when the asset doesn't load. Read by `truth::livestock_specials` onto `Prefabs` (optional). | 11 entries |
| `livestockspecies.json` | `LivestockDump.cs`: each `LivestockSpecies` a LivestockAnimal prefab's `Species` names (`AdultFemale`/`AdultMale`/`ChildFemale`/`ChildMale` paths, `SaleValueScale`), keyed by the asset ref entities.json writes. Read by `truth::livestock_species` onto `Prefabs` (optional: without it an infant never grows). `RSF_TRUTH_ONLY=livestockspecies`. | 2 |
| `manifest.json` | The build id, `Rust.Protocol` read by reflection (these are consts, so compiled values would come from the build the mod was compiled against), `BuildInfo.Current`, Unity version, manifest CRC, worldsize/seed, per-file counts, errors, and UTC timestamps. | — |

## Oracle (`src/Oracle*.cs`, `data/oracle/`)

Generic vanilla oracle + differential fuzz for pure, native and live-object fns: one toml per fn,
no C# per question.

- **Config** `data/oracle/<name>.toml`: `fn = "Type::Method"` (managed or icall, private too;
  overload picked by `args`); `args` = type specs `f32 f64 i32 i64 bool vec2 vec3 quat` or
  `Full.Type(spec,…)` (built by its constructor). Optional: `this` = selectors (`Type:path` = first
  live object then a member path, `Type::static.path`) or `{ new = "Type", args = [...] }` (a fresh
  object per row; `params T[]` ctors pack); `state` = member paths of each `this` recorded in the
  header; `set` = `[{path, type}]` assigned before the call; `read` = member paths appended to the
  outputs; `sync_physics`; `seed`; `known` = mismatch reason (report, don't fail).
- **Generators** `[[gen]] in = [one per flat slot]`, `count`: enumerating `list` (numbers, `"0x…"`
  bits, `"nan" "inf" "-0"`), `edges` (f32 specials), `ulps = N` with `around = [...]` or `live =
  "keys[].time"` (a path on `this`) — expanded as a product × `count`; drawn per row `range`,
  `log10`, `bits` (any f32/i32 pattern), `between = [i, j]`, `plus = i` (+ inner draw), `same`,
  with `zero`/`neg` probabilities. Examples: `curve-*.toml` (native `AnimationCurve.Evaluate`:
  live Climate curves, random two-key curves), `tod-celestials.toml` (set/read).
- **Run** `SERVER_DIR=<your clone> task oracle:run [NAMES="a b"]` (background; `tools/oracle-run.sh`):
  `oracle spec` → one truth-only boot (`RSF_TRUTH_ONLY=oracle`, `RSF_ORACLE_IN`, world 1000/12345,
  port 28955, mod in `out/truth-stage/oracle/bin`) → `out/truth-stage/oracle/run/oracle.<name>.jsonl`
  → copied to `data/oracle/<name>.jsonl` (`IMPORT=0` stages only). Rows: header `{fn, world, in,
  this:[{sel, state}]}`, then `{t, in, out | err}`; f32 = 8 hex digits, f64 = 16, ints as numbers.
- **Check** `task oracle` (part of `task vectors`): a crate's `tests/oracle.rs` calls
  `rsf_vectors::oracle::check(name, |oracle, row| Some(vec![Out::F32(port(row.f32(0)))]))` and
  `.assert()`: exact / mismatched / skipped / vanilla errs, max ulps, the first and worst inputs.
  `RSF_ORACLE_DIR=$PWD/out/truth-stage/oracle/run task oracle` checks staged rows before import.

## Spec dump (`src/SpecDump.cs`, `tools/truth/specs/`)

"What does vanilla hold in field F of every T on world S/N" with no new C#: one boot, one command.

    SERVER_DIR=<your clone> SPEC=tools/truth/specs/decayentities.json SIZE=1000 SEED=12345 \
      MAP=out/m2-26139947/proceduralmap.1000.12345.289.map PORT=<29100+20k> \
      tools/locked.sh vanilla sh tools/truth-run.sh          # background it: ~1 min with MAP

- `SPEC=` makes truth-run.sh pass the file as `RSF_DUMP_SPEC`, default `RSF_TRUTH_ONLY=dump` (no other dumper, no
  watch), `DEST=out/dump/<spec stem>/`, mod built in `out/dump/bin/<build>`. `MAP=` (a cached `.map`) skips world
  generation; without it the world is generated from `SIZE`/`SEED`.
- Spec: a JSON object, or an array of them (one boot, several files). Commit names only, never values.
  - `name`: output stem → `<name>.<size>.<seed>.json`, or `.t<s>.json` for `at` > 0.
  - `type`: rows are objects that are this type (`FindType`: full name, `UnityEngine.` tried too).
  - `from` (optional): an oracle selector (`Type::static.path`, `Type:path`); a list or a dictionary's values in
    its order. Default: a `BaseNetworkable` type walks `BaseNetworkable.serverEntities` (registration order);
    another Unity type is `FindObjectsOfType(type, true)` (inactive too, no assets), sorted by hierarchy path.
    Anything else needs `from`.
  - `fields`: member paths (any field or property, private too, walking base types; `a[2]`, `a[]` last only)
    plus `$type` (runtime type name), `$path` (hierarchy path), `$owner` (the `BaseEntity` at or above a component).
    A null on the way gives null; a throwing member gives `"<error: …>"` for that cell only.
  - `prefab` (optional): glob (`*`) on the owning entity's `PrefabName`. `where` (optional): `{path: value}`,
    all must hold; a value is JSON equal (floats as numbers), an enum's name, or a list of alternatives.
  - `at` (optional): seconds after boot (`Time.time`), a number or a list: one file per time. The run stays up
    until the last; raise `TIMEOUT` past it.
  - `floats`: `bits` (default; f32 as 8 hex digits, f64 as 16, vectors as lists) or `values`.
- File: `{spec, build, world, secondsAfterBoot, time, rows:[{<field>: value}]}`. Values use the oracle codec
  (`OracleValues.Encode`): bools as JSON bools, a Unity object as its name, enums as ints, other structs and
  classes as their public fields and properties (depth 4). Errors land in `manifest.json` `errors["dump.<file>"]`.
- Runtime-random state differs boot to boot (e.g. dive-site mission points: which prefab and where); compare one
  boot's rows, or add the old dumper's name to `RSF_TRUTH_ONLY` to get both from one boot (spec `name`s must not
  collide with a dumper's file).
- Cannot: call methods with arguments (the oracle does), read a non-Unity object without a `from` root, flatten
  a list mid-path, follow a pointer into native memory, or pick a moment other than seconds after boot (a frame,
  an event, a player action: a replay/REPRO dump). Times are game seconds after the dump trigger, not wall time.

## Serializer (`src/Ser.cs`)

- Follows Unity's serialization rule: fields that are public or `[SerializeField]` and not
  `[NonSerialized]`, walked up to the nearest `BaseEntity`, `MonoBehaviour` or
  `ScriptableObject`.
- Object keys are sorted in ordinal order. Lists keep their source order, and each top-level
  record list is sorted by id or path.
- Unity Object references become `item:<shortname>` or `<Type>:<name>`. Only the inline set
  (`LootSpawn` in loot.json) is expanded, because asset names are ambiguous.
- `ResourceRef`/`GameObjectRef` → manifest path. `Translate.Phrase` → English. `LayerMask` →
  int. `Bounds` → center/extents. `AnimationCurve` → `[time, value, in, out]` keys.
- Markers for things not expanded: `<cycle>`, `<depth>`, `<truncated>`, `<error: T>`. Floats are
  written round-trip; NaN/Infinity become strings; -0 stays `-0.0` (`Out.SignedZero`: Mono's
  "R" format drops the sign, which flipped node rotations like (0,-0,-0,1) before 2026-11-03).
- **Gotcha:** `PrefabAttribute.PreProcess` removes the component (`PrefabAttribute.cs:207`).
  Unity's `==` then reports every attribute as destroyed, and `.name` throws, but the managed
  fields stay valid. `Ser.Alive` and `NameOf` handle this. Use `hierachyName` and the cached
  transform fields; never use `.name`.

## Not dumped / limits

- **Tech-tree research cost** (`Workbench.ScrapForResearch(def, level, out tax)`) needs a
  workbench instance. Only the research-table cost is dumped.
- **World-dependent data** (monument spawn groups, placed loot, current population density)
  comes from the bundle side (rustmap-assets `spawngroup`/`lootmap`) or from a world-specific
  run.
- **Name collisions:** `ProtectionProperties` and `BuildingGrade` refs use the asset name, and
  one protection asset has an empty name.
- **Non-serialized runtime state** is not dumped, except where a dumper calls the game's own
  getter (`GetCraftTime`, `CostToBuild`, `maxHealth`).
