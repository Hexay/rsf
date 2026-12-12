# Plugin proxies, network and CUI

Part of `docs/server/PLUGINS.md`: what the stand-in serves plugins from the server's world.

## Proxies

`dotnet/Standin/Impl` + `dotnet/RsfHost`.

- Unity component model: `GameObject` holds its components (`GetComponent*`, `AddComponent`),
  `Transform` holds a world pose; plugin `MonoBehaviour`s get Awake/OnEnable/Start/Update/OnDestroy,
  `Invoke*` timers and per-frame coroutines (`Behaviours.cs`, ticked from `Driver.Frame`).
- Entities: `RsfHost/Entities.cs` keeps one proxy per net id of the vanilla type from truth
  entities.json, refreshed from `HostApi.entities/entity` (`rsf_plugins::WorldView`).
  `FindObjectsOfType` and `Resources.FindObjectsOfTypeAll` list them.
- Prefab templates (`GameManager.FindPrefab`, `GameObjectRef`) and item mods
  (`ItemDefinition.GetComponent<ItemModX>`) are built from truth's serialized fields
  (`TruthObjects.cs`); `GameManifest.Current` lists the prefabs.
- `GameObject`/`Transform`: world position, rotation, scale, `TransformPoint`; a component's
  `name` is its GameObject's.
- `TerrainMeta.Path.Monuments`/`Landmarks` are MonumentInfo proxies from truth
  `monuments.<size>.<seed>.json` of the server's map (`rsf.world`; `RsfHost/Monuments.cs`: name =
  prefab path, pose, type, tier, bounds, safe zone), also found by `FindObjectsOfType<MonumentInfo>`.
  A world without its file has none.
  Dungeon cells/links, roads and rails stay empty. `displayPhrase` comes from truth's
  `displayToken`/`displayEnglish` (empty until truth is re-extracted with them).
- `TerrainMeta.HeightMap`/`WaterMap`/`TopologyMap` sample the server's maps through
  `HostApi.terrain` (`rsf_plugins::Terrain`: `GetHeight(Vector3)`, `GetTopology(Vector3[, mask])`,
  `WaterLevel.GetWaterLevel`; `Standin/Impl/Terrain.cs`); `TerrainMeta.Size`/`Position` follow
  `server.worldsize`. Other overloads (normalized coords, slopes) and BiomeMap/AlphaMap are not
  served.
- `Physics`/`PhysicsScene` queries (`Raycast`, `RaycastAll`/`NonAlloc`, `SphereCast`, `Linecast`,
  `OverlapSphere`/`Capsule`/`Box`, `CheckSphere`/`Capsule`/`Box`) run the server's rsf-physics
  world through `HostApi.physics` (`rsf_plugins::PhysicsQuery`, `plugins/queries.rs`). Vanilla's
  public overloads run; `Standin/Impl/Physics.cs` serves the engine externs under them
  (`TypeSelection.ServedQueries`). A hit's `collider` is a proxy: on the entity's GameObject for an
  entity's collider (so `GetEntity()`/`ToBaseEntity` work), a `TerrainCollider` named "Terrain",
  or one unnamed `MeshCollider` per map collider, with the hit's layer. Capsule and box casts are
  not served. Triggers are never in the server's world.
- `World.Serialization.world.prefabs` holds the server map's prefab records (`HostApi.world_prefabs`,
  read at boot; maps and paths stay empty). `BaseEntity.Query.Server` is an EntityTree whose
  PlayerGrid holds the connected players (added at connect, moved each frame, removed at
  disconnect, as vanilla's); its entity and brain grids stay empty.
- `SpawnHandler.Instance` mirrors the server's populations (`RsfHost/SpawnSync.cs` ↔
  `populate/plugin.rs`, once a second): `AllSpawnPopulations` with their fields,
  `SpawnDistributions` with Count/Density and `GetTargetCount`. Field edits go back as `set`;
  `FillPopulations`/`EnforceLimits` run the server's (`HostApi.spawn_command`).
- `BasePlayer.WaterFactor()` is the server's (`HostApi.water_factor`); `ServerMgr.persistance` is
  an in-memory UserPersistance (names fall back to the player proxies).
- `NavMesh.SamplePosition` samples the Gen2 navmesh (`rsf.navmesh`, crates/rsf-nav; Unity's
  sphere of `maxDistance` as a box, clipped); false without one.
- `BaseNetworkable.serverEntities`: `Find`/`Contains` ask the server per id; enumeration and
  `Count` refill the list with every entity proxy once per managed call
  (`Standin/Impl/EntityRealm.cs`, `Entities.SyncRealm`).
- A game component's trivial default ctor runs (only field initializers), so plugin subclasses
  of `TriggerBase` etc. construct (`MemberEmit.Ctor`). Auto-properties keep vanilla's
  initializers, as fields do. A throwing override whose base has an impl of the same signature is
  dropped, so the impl serves the subclasses; a non-virtual impl of a vanilla virtual method
  drops every override (`MemberEmit.BaseHasImpl`, `ImplIndex.IsFinal`).
- `GameManager.CreateEntity` + `Spawn()` spawn on the server at once (`HostApi.spawn` →
  `entity::spawn::create_entity`, the scenario creator's path); the proxy becomes that entity's.
  Player prefabs are refused. `Spawn` serves every subclass (`Standin/Impl/Spawn.cs`, vanilla's
  overrides dropped) and stays virtual, so plugin classes override it.
- Served plainly (`Standin/Impl/Unity.cs`, `Components.cs`, `Physics.cs`, `ColorUtility.cs`,
  `Behaviours.cs`): `SetPlayerFlag`/`HasPlayerFlag`, `SetFlagLocal`, `SendNetworkUpdate` (a no-op:
  write-back sends), `BasePlayer.Command`, `Transform.SetPositionAndRotation`/`Rotate`,
  `ColorUtility.TryParseHtmlString`, `InvokeRandomized` (no variance draw) and `InvokeHandler`,
  `Application.dataPath` (`<server>/RustDedicated_Data`), plugin-made colliders' and rigidbodies'
  settings (`isTrigger`, `radius`, `velocity`, `isKinematic`; nothing simulates them).
- `FileSystem.Backend.cache` holds the truth prefab paths as keys (values null; loads throw).
- `PlayerInventory.loot` is a `PlayerLoot` that is always empty (the open panel is not mirrored);
  its `Clear()` and `BasePlayer.EndLooting()` close the server's panel (PLUGINS-HARMONY.md § Plugin calls).
- `Transform` keeps a parent hierarchy (`Standin/Impl/Transform.cs`): local pose stored,
  `position`/`rotation` composed through the parents; unparented reads return the stored pose.
- `RelationshipManager.FindTeam`/`FindPlayersTeam` read the server's team (`HostApi.team`:
  id, leader, members) into one `PlayerTeam` proxy per id (`Standin/Impl/Teams.cs`); a plugin's
  edits to it stay in the proxy.
- `SingletonComponent<T>.Instance` and static `ServerInstance` properties are otherwise
  unpopulated proxies; `TOD_Sky.Instance.Cycle` follows the server's sky clock and plugin
  changes go back as `Effects.sky`; `SunriseTime`/`SunsetTime` are the server's
  (`metabolism::sun::sun_times`, a port of UpdateCelestials) (`WorldSync.cs`).
- `Climate.Instance` (`RsfHost/ClimateSync.cs`): `WeatherPresets` and `Weather` chances from truth
  weather.json; before each frame `WeatherState` (wind, rain, thunder, rainbow, fogginess,
  coverage), `WeatherStateBlend`, the three seeds and previous/target/next presets are the
  server's `Climate.Update` (`HostApi.weather` → `metabolism::weather::state`). Other preset
  fields stay at Reset's -1 (weather.json does not carry them).
- `Skinnable.All` comes from truth skinnables.json (`RsfHost/Skinnables.cs`; asset references
  null; without the file it stays null and the host warns), so `Rust.Workshop.Approved` initialises (Kits, ServerRewards, skin plugins).
- `UnityEngine.Time` is the server's sim clock since boot (`RsfClock`, set per frame);
  `realtimeSinceStartup` too, so replays stay deterministic. Coroutines honour `WaitForSeconds`,
  `WaitUntil`, `WaitWhile` (`Yields.cs`) and wait for an `AsyncOperation` to be done.
- Player proxies and the player prefab template carry `PlayerMetabolism` and `PlayerInventory`.
  `RsfHost/PlayerSync.cs` fills them from the server once per managed call:
  - Metabolism: 13 attributes as (value, min, max), in `rsf_plugins::METABOLISM` order
    (`HostApi.metabolism`).
  - Inventory: the main/belt/wear items as `ItemInfo` (`HostApi.inventory`; instanceData's
    `blueprintTarget`/`dataInt` included, so `blueprintTargetDef` works). The containers are
    rebuilt only when that list changed.
  `Players.RefreshAll` re-reads every connected player at frame start. `ItemManager.bpList`,
  `ItemDefinition.Blueprint` (non-craftable ones too) and Initialize's lookups (`itemToBlueprint`,
  `defaultBlueprints`, `ingredientToBlueprints`) come from truth blueprints.json
  (`RsfHost/TruthData.cs`). A player proxy's `ItemCrafter.queue` mirrors the server's (read-only)
  and `PlayerEyes.bodyRotation` is the server's. Entity proxies start with their prefab's truth
  fields; a gun's `primaryMagazine` is the server's, a `contents` write goes back; a livestock
  animal's `Genes` and `IsMale` are the server's (read-only: `GeneScale`, `Expressed`). Server convars
  sit in `ConsoleSystem.Index.Server` (`RsfHost/ServerConvars.cs`): `String`/`Set` are the server's.
  `PersistantPlayerInfo` is not mirrored: the server has no per-player blueprint store yet.
- `GameManifest.GUIDToObject` resolves through `GUIDToPath` to the prefab template (HumanNPC loads).
- Write-back (`RsfHost/WriteBack.cs`): after every managed call, each entity proxy's position,
  flags (a player's PlayerFlags) and health are diffed against the server's last values; changes
  go out as `EntityWrite`s and apply through `plugins/writes.rs` (players: `BasePlayer.Teleport`;
  flags: `SetFlag` per bit; health: the clamped setter; metabolism values: `WRITE_METABOLISM`, which
  marks it dirty). `BasePlayer.GiveItem` and `PlayerInventory.GiveItem` queue `ItemGive`s
  (`give_split`, `note.inv`). Other field writes (player item fields, PersistantPlayerInfo, skins)
  stay in the proxy.
- Storage containers (`RsfHost/ContainerSync.cs`, `Standin/Impl/Containers.cs`): the
  `StorageContainer.inventory` getter mirrors the server's `LootInventory` (`HostApi.container`)
  once per managed call, kept as is while it matches. After the call a changed container (items,
  amounts, skins, slots, capacity) goes back whole (`set_container` → `plugins/writes.rs
  apply_set`: same uid and item = kept, others removed, new ones get server uids). Items with
  `Item.Remove` pending (position -1) count as gone. OnLootSpawn applies its edits at once. A
  `LootableCorpse`'s `containers` (main, wear, belt) mirror `PlayerCorpse` the same way, read
  where the proxy is seen; each is asked by `net id | (slot + 1) << 56` (`plugins::view::corpse_slot`).

## Network and CUI

`RsfHost/NetServer.cs`, `plugins/net.rs`.

- The stand-in's `Network.Net.sv` is `NetServer`: vanilla's own NetWrite/ClientRPC bodies build
  each packet, and `ProcessWrite` hands the bytes plus the recipients' SteamIDs to the server
  (`Effects.packets`), which sends them unchanged. `BaseNetwork.Multithreading` is off.
- At boot the server spawns the `CommunityEntity` (`community.prefab`) if the save did not restore
  one (only with plugins on; its id is taken with `NetIds::aside`, so other ids do not shift), and
  passes its net id as `rsf.community`, so
  `CommunityEntity.ServerInstance` is its proxy. CuiHelper's AddUI/DestroyUI/DestroyUIs are
  vanilla's ClientRPCs from it. `BasePlayer.SendEntitySnapshot` (Oxide sends the community
  entity on connect) goes to the server's `send_snapshot`. The StringPool lookup ignores case,
  as vanilla's does.
- Proxies carry `net.group`: one `Group` per server group id (`EntityInfo.group`), its
  `subscribers` re-read (`HostApi.group_subscribers`) once per managed call that sees it
  (`NetGroups`), so `RpcTarget.NetworkGroup` ClientRPCs reach the group.
