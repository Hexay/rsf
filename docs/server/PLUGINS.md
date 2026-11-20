# Oxide/uMod plugins

`+rsf.plugins <dir>` runs real Oxide (built from source) and unmodified uMod `.cs` plugins inside
rsf-server. CoreCLR is embedded through hostfxr and runs in-process on the sim thread. It is off by
default: without the flag there is no `Plugins` resource, and every entry point returns at its first
lookup. Design and boot recon: `research/12-mod-compat.md`, `research/plugins-oxide-recon.md`. State
and next steps: `research/plugins-handover.md`.

## Build and run

- `task plugins:build` builds `out/plugins/<build>/`:
  - `dotnet/oxide/fetch.sh` clones Oxide.Common, Core, CSharp, MySql and Rust at pinned commits into
    `out/oxide-src/` and applies `dotnet/oxide/patches/*.patch`. Oxide is never vendored.
  - Oxide.MySql sits in the host dir with MySqlConnector unmerged (upstream ILRepacks it), so it loads
    as a core extension and plugins can compile `using MySqlConnector;` (XPerience). Oxide.SQLite
    is not built: no top-50 plugin uses it.
  - `task standin` generates the stand-in Assembly-CSharp. Its decompile of vanilla bodies (~35 s)
    is cached in `out/standin-cache/` (`--cache`, `StandinGen/BodyCache.cs`: keyed by every
    `Managed` dll, the type list and the generator's binaries; newest 3 kept), so a rebuild with
    the same game build skips it: host rebuild 81 → 38 s. The compile is deterministic (same
    inputs, byte-identical stand-in).
  - `dotnet/RsfHost` is compiled.
- `+rsf.plugins <dir>` is Oxide's root: `plugins/`, `config/`, `data/`, `lang/`, `logs/`.
  `+rsf.pluginhost <dir>` (default `out/plugins/26139947`) points at the built host.
- Compiles run in-process (`dotnet/oxide/Oxide.CSharp/RoslynCompiler.cs`). A source with compile
  errors is not compiled again until its file changes (`CompilableFile.FailedSourceAt`); a
  dependent of it fails with "requires missing dependencies" (upstream re-added the failed
  dependency to every new compilation and looped forever). Errors caused by a missing required
  plugin read "Missing dependencies: X", as upstream's CompilerService reports them.
- Plugins compile against the running .NET with a Mono-shaped surface (`Oxide.CSharp/MonoSurface.cs`):
  a BCL member Unity's Mono lacks is hidden, so overloads bind as on vanilla (MonumentAddons'
  `string.Join("/", ArraySegment)` was CS0121 against .NET's `params ReadOnlySpan`). The Mono
  copies are the stand-in's `monobcl/` (StandinGen copies the game's `Managed` BCL), copied into
  the host; without them nothing is hidden. Shaping (Cecil over every framework dll, ~3 s) runs once:
  the rewritten images are cached in `<host>/monobcl-shaped/<key>/` (key: framework paths, sizes
  and mtimes, monobcl contents, `MonoSurface.Version`; bump it when what is hidden changes; delete
  the dir to force a reshape). Language version is C# 11, what released Oxide.Compiler
  (Roslyn 4.5) gives for Oxide's Preview: C# 14's first-class spans bind `array.Reverse()` to the
  void `MemoryExtensions.Reverse(Span)` (BoxLooters, CS0023).
- Boot waits for plugin loads at most `OxideMod.BootLoadTimeout` (90 s, wall clock: Oxide's own
  compile timeout runs on the engine clock, which stands still during boot), then logs what is
  still loading and goes on; those loads finish in later frames.
- To change a patch, edit it in `out/oxide-src/<repo>`, then
  `git -C out/oxide-src/<repo> diff > dotnet/oxide/patches/<repo>.patch`.

## Layers

| part | where |
|---|---|
| hostfxr boot, C ABI (`ABI_VERSION` 18; the HostApi table in `host_api.rs`), hook bitset, large sigaltstack per calling thread | `crates/rsf-plugins` (`hostfxr.rs`, `abi.rs`, `hooks.rs`, `altstack.rs`, `lib.rs`) |
| server glue: boot in `Sim::new` before the startup's spawns (Oxide loads before SaveRestore), OnServerInitialized on the first step, frame, entry points, effects | `crates/rsf-server/src/plugins/` |
| managed driver: Oxide boot and frame, console and chat dispatch, player proxies, load report | `dotnet/RsfHost` (`Driver`, `Commands`, `Players`, `Entities`, `EntityHooks`, `Routing`, `Prefabs`, `WorldSync`, `TruthData`, `Monuments`, `LoadReport`) |

A host built for another `ABI_VERSION` refuses to boot: after a merge that raises it, rebuild the
shared host (`task plugins:build`).
| stand-in Assembly-CSharp: vanilla signatures; unimplemented members throw `Rsf.Standin.NotImpl` (logged as hits) | `dotnet/StandinGen` → `out/standin/<build>/`; hand impls in `dotnet/Standin/Impl` |

Gotchas:
- A process holds one CoreCLR, so at most one test per test binary may boot it.
- CoreCLR turns NullReferenceExceptions into SIGSEGV handled on the sigaltstack. Rust's 8 KiB
  alt stack overflows, so every call into the host (`with_view`) installs a 1 MiB one on its thread
  (`altstack::ensure_large`): the host boots in `Sim::new` and runs on the sim thread.

Stand-in generation rules:
- Members are public, as Oxide's Publicizer makes them, except where its rule keeps the access. A
  `protected` virtual of a `Unity*` assembly (which the Publicizer skips) stays protected, and so do
  overrides of it and of external protected members. This is why SignArtist's `protected override
  ReceiveData` compiles (`Signatures.Access`, `TypeSelection.KeepsProtected`). Plugins compile
  with `OXIDE_PUBLICIZED` defined, as Oxide does with Publicize on (MonumentAddons' overrides).
- Attribute ctors and pure engine members run vanilla (`IsEngineManaged`, `Purity`); engine
  externs plugins hit have managed impls (`Impl/Quaternion.cs`, `Impl/Random.cs`; Random is
  System.Random, not Unity's stream).
- Every field is a real field with vanilla's initializer (decompiled in-process by
  ICSharpCode.Decompiler, `StandinGen/Bodies.cs`); a non-literal initializer runs under
  `NotImpl.Init`, so one that throws leaves the field default. Auto-properties and field-like
  events are data on every type.
- Plain data types (`TypeSelection.RunsVanilla`: game types not derived from `UnityEngine.Object`)
  run vanilla's decompiled ctors, methods, accessors and static ctor. `UnityEngine.Object` types
  throw, except members whose IL only reaches the BCL, data types, impls or other such members
  (`Purity.cs`: PrefabName, HasFlag, health getters…). An iterator's state machine counts as pure
  while it is being checked (its GetEnumerator news itself: `BasePlayer.allPlayerList`).
- Engine value types and static classes of UnityEngine.CoreModule (`IsEngineManaged`: Color,
  Vector4, Quaternion, Rect, Assert…) run their decompiled bodies, ctors and static initializers
  when Purity accepts them; externs (no IL) throw unless an impl displaces them (`Time.cs`).
- A decompiled body that fails to compile falls back to the throwing body (`report.txt` counts and
  groups them; `members.tsv` gives each one's error in a sixth column).
- Burst: `X$BurstManaged` is emitted as `X_0024BurstManaged`, and a `[BurstCompile]` entry point's
  call through its `…$BurstDirectCall.Invoke` stub becomes a direct call to it (`MemberEmit.Unburst`).
- An impl partial displaces the generated member by name or signature. Explicit interface members
  are keyed `~Name`. An impl method or property written without `virtual`/`override` drops
  vanilla's overrides of it, and the generator then gives its declaration vanilla's virtual-ness
  (`ImplVirtual.cs`), so plugin overrides compile. `report.txt` lists those and every method vanilla
  lets a subclass override that the stand-in does not (`standingen virtuals <dll> <Managed>`;
  must be empty).
- Empty facade assemblies (`facades/`) named after the merged game/engine assemblies (plus
  `System.Drawing`) satisfy plugins' `// Reference:` file check. System.Drawing.Common stays 4.7
  (bitmaps through libgdiplus); its types the runtime moved (ColorTranslator) are hidden from
  plugin compiles (`Oxide.CSharp/RoslynCompiler.cs` `HideMoved`).
- `Debug.Log*` fire `Application.logMessageReceived(Threaded)`; Get/SetStackTraceLogType keep a
  per-type value (`Standin/Impl/Logging.cs`).
- `task plugins:build STANDIN=out/x/standin PLUGINHOST=out/x/host` (and `modscan:load PLUGINHOST=…
  LOADOUT=…`) builds a worktree's own host instead of the shared `out/plugins/<build>`.

Proxies (`dotnet/Standin/Impl` + `dotnet/RsfHost`):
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
- `TerrainMeta.Path.Monuments`/`Landmarks` are MonumentInfo proxies from truth `monuments.json`
  (`RsfHost/Monuments.cs`: name = prefab path, pose, type, tier, bounds, safe zone), also found by
  `FindObjectsOfType<MonumentInfo>`. They are the truth's world, not necessarily the server's map.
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
  its `Clear()` and `BasePlayer.EndLooting()` close the server's panel (PLUGINS-HARMONY.md).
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

Network and CUI (`RsfHost/NetServer.cs`, `plugins/net.rs`):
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
- Harmony is Lib.Harmony 2.4.2. 2.3.x threw on every patch under .NET 9+ (abstract
  `LocalBuilder`). Patches apply to stand-in methods, so they run when managed code calls them;
  server-side calls of ported methods go through them by Harmony routing (`PLUGINS-HARMONY.md`).

## Harmony routing and plugin calls

Server-side calls of ported methods run their Harmony patches at the routed sites, and stand-in
methods whose effect is the server's (SetParent, Hurt, EndLooting…) queue our port: see
`docs/server/PLUGINS-HARMONY.md`. HarmonyMods/*.dll load at boot through vanilla's HarmonyLoader.

## Server call sites

| vanilla point | ours | Oxide hook |
|---|---|---|
| ConsoleSystem.Run | `console::run` → `plugins::console` (before the built-ins) | `IOnServerCommand`, then the command index; `[Info]` log lines during the call become the reply |
| ConVar.Chat.sayAs | `conn/chat_say` → `plugins::chat` (`true` = not broadcast) | `IOnPlayerChat` (`/` chat commands, bool return) |
| ConnectionAuth.OnNewConnection, after the auth level | `conn/handshake` → `plugins::user_approve` | `IOnUserApprove` (PLUGINS-HOOKS.md) |
| BasePlayer.PlayerInit end | `entity/player::player_init` → `plugins::player_connected` | `IOnPlayerConnected` |
| BasePlayer.OnDisconnected start | `conn::on_disconnected` → `plugins::player_disconnected` | `OnPlayerDisconnected` |
| SaveRestore save | `persist::save_now` → `plugins::server_save` | `OnServerSave` |
| server tick | `sim` step end → `plugins::frame` | Oxide `OnFrame` (timers) |
| shutdown | `plugins::shutdown` | `IOnServerShutdown`, then unload |

Entity hooks (spawn, kill, damage, loot, gather, build, teams…): `docs/server/PLUGINS-HOOKS.md`.

## Outbound HTTP

Nothing a plugin sends leaves the machine, and no host name is resolved. Every request ends in one
sink, `Oxide.Core.Libraries.OutboundHttp.Send` (`dotnet/oxide/patches/Oxide.Core.patch`): it logs
`[rsf] outbound HTTP <method> <host> from <plugin>` at info and completes on a later tick with code
0 and an empty body, as for an unreachable host. Enabling real sends is a change to that one
method (Oxide's original transport is kept as `WebRequest.StartHttp`).
- Oxide `webrequest.Enqueue*`: `WebRequest.Start` hands the request to the sink; the callback gets
  `(0, "")` through Oxide's usual NextTick.
- `UnityWebRequest` (`Get`/`Post`/`Put`/`Delete`/`Head`, `SendWebRequest`), `WWWForm`,
  `DownloadHandlerBuffer`: `Standin/Impl/WebRequest.cs`. The operation completes through the sink:
  `result` = `ConnectionError`, `responseCode` 0, `error` "Cannot connect to destination host",
  empty download; `yield return` and `completed` wait for it.
- Backstop for direct `System.Net` use (WebClient, HttpClient; 1 of the top 200):
  `RsfHost/OutboundGuard.cs` sets the default proxies to one whose `GetProxy` throws, before any
  socket or DNS lookup. A request that sets `Proxy = null` itself is not covered.

Plugin output comes back as `Effects` (`plugins/effects.rs`):
- chat: Oxide.Rust's raw `chat.add 2 0`, to one player or broadcast;
- client console commands;
- server console lines;
- replies;
- entity writes and item gives (`plugins/writes.rs`);
- packets and entity snapshots (`plugins/net.rs`).

Boot info lines feed stand-in data: `server.*` convars and `rsf.truth`. From the truth dir,
`TruthData` loads `items.json` into ItemManager and `stringpool.json` into StringPool.

## Tests and tooling

- `crates/rsf-plugins/tests/host.rs`: boots Oxide with one plugin of ours and checks console
  replies, chat commands, IOnPlayerChat, item lookup and the report; plus a dependency that fails
  to compile (compiled once, its two dependents fail as missing, boot in seconds). It skips without .NET or the
  host, and when `out/plugins` holds another branch's ABI.
- `crates/rsf-server/tests/server/tests/plugins/`: two real top-50 plugins (`out/modscan/src/oxide`, from
  `tools/modscan/fetch.sh`) plus plugins of ours (timer, entity hooks, write-back, give, sunrise),
  run through the server harness. The `RsfHooks` plugin (`tests/plugins/hooks.rs`) covers CUI on
  the wire, a network-group ClientRPC, the community snapshot on join, gather (triples a pine's
  wood), a pickup it blocks, the post-hooks, and the CanBuild/OnEntityBuilt arguments.
  `tests/plugins/harmony.rs` runs Vanish's real Teleport prefix at our port (original run,
  skipped, and a plugin's own call), Vanish's gate prefixes (effect, ownership), a CanBeLooted
  postfix and the dispenser gates (a scaled gatherDamage, skipped give and finish bonus). `tests/plugins/player.rs` checks the metabolism and inventory sync, a metabolism
  write-back, OnPlayerHealthChange, CanLootPlayer's bool and an OnPlayerDeath cancel.
  `tests/plugins/teams.rs`: OnTeamCreated with FindPlayersTeam, an OnTeamLeave cancel, the disband
  pair, CanMoveItem refusing a player's and a loot item's move. `tests/plugins/spawn.rs` (the
  harness runs on the building fixture's content: campfire, bags, locks, deployer, hemp, a chair):
  Die, SendMessage, a campfire's StartCooking/StopCooking, DismountPlayer `lite`, OnItemDeployed,
  OnGrowableGather, both OnPlayerRespawn forms (SpawnPoint, a replacement bag), OnStructureRepair,
  OnEntityDismounted. `tests/plugins/items.rs`: OnPlayerViolation, OnItemUse's int, the
  container add/remove pair, OnFuelConsume, CanAcceptItem refusing a belt slot.
  `tests/plugins/loot.rs`: a
  BetterLoot-style OnLootSpawn fill at spawn and refresh, a LootMultiplier-style edit after it.
  `tests/plugins/world.rs`:
  `Physics.Raycast`/`OverlapSphere`/`PhysicsScene` against the server's ray, `NavMesh` without a
  navmesh, `serverEntities` Find/enumeration, `CreateEntity`+`Spawn`, both outbound HTTP paths
  failing locally, and the sample HarmonyMod (`dotnet/HarmonyModSample`, built by
  `plugins:build` into `<host>/testmods`) loaded with its prefix answering. Skips on another ABI. A worktree's own host:
  `RSF_PLUGIN_HOST=out/x/host`. Run by hand, the test binary needs libsteam_api.so:
  `LD_LIBRARY_PATH=<build_directory>/<profile>/build/steamworks-sys-*/out` (`build_directory` from
  `cargo metadata --format-version 1 --no-deps`, under `/srv/agents/cache/cargo/`;
  `tools/fixgate.sh` sets it).
- Load check (`task modscan:load`, one plugin per process, `-j N` at once) and runtime soak (`task plugins:soak`,
  the clean loaders together with bots playing): `docs/server/PLUGINS-SOAK.md`.

## Vanilla+Oxide reference

The soak's yardstick: vanilla 26139947 with Oxide built from source (net35/net48 on the game's
Mono), same plugins, world, grants and bots. Recipe `tools/oxide-ref/` (our patcher console and
patches only); everything it clones, builds and installs lands in `out/oxide-ref/` (a reflinked
copy of the install: never the shared one). No root, no Steam login (anonymous server login,
loopback auth through `tools/tap-run.sh`'s RsfTap mod).
- `tools/oxide-ref/build.sh [tools sources libs patcher patch rust compiler install verify]`
  (background, idempotent). Oxide.Rust is pinned to aa85087 (2635.289.1): its Rust.opj patches
  26139947 with every hook; the later 2635 commit targets another build and aborts. The patcher is
  Oxide.Patcher's own Patching/OpjData sources under a headless console (`patcher/`).
  Oxide.Compiler is built from source in place; Oxide.CSharp's downloader is patched off.
- Outbound HTTP stays local as on ours (`patches/Oxide.Core.patch`): webrequests fail on a later
  tick, System.Net and UnityWebRequest are refused, all logged to `refused.txt`. Side effect: vanilla's
  own api.facepunch.com check (Rust+) is refused too.
- `tools/oxide-ref/soak.sh` (background, one vanilla: ~6 GB): the soak's set (`LOAD` = a load.json,
  `ok` plugins + `// Requires:`), bigmap 2000/2026 save, `oxide.grant user *` over RCON, 3 auto + 2
  scripted bots for 240 s, RCON `quit`. Output `$RUN` (default `out/oxide-ref/run1`): `report.md`
  (Oxide log errors grouped as soak.md, plus `[Plugin]` server-log lines), `hook-counts.tsv`,
  `outbound.txt`.
- Hook counts on both sides: `patches/Oxide.Core.hook-counts.patch` (calls reaching ≥1 subscribed
  plugin, `$RSF_HOOK_COUNTS`, rewritten every 10 s and at shutdown). `<file>.detail` splits each
  hook by its first two arguments' types, and the hooks in `$RSF_HOOK_CALLERS` (comma list) by their
  `$RSF_HOOK_DEPTH` (default 3) nearest non-Oxide stack frames (plugin frames are `Oxide.Plugins`: skipped). For ours, apply it to
  `out/oxide-src/Oxide.Core` after `dotnet/oxide/fetch.sh`, build a host into its own dir, run the
  soak with `RSF_HOOK_COUNTS` and that `--host`, then `git apply -R` it. Oxide-internal `IOn*`
  hooks differ by design (ours calls the public hook directly). Results: `research/plugins-handover.md`.
