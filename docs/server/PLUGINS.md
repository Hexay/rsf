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
  - `task standin` generates the stand-in Assembly-CSharp.
  - `dotnet/RsfHost` is compiled.
- `+rsf.plugins <dir>` is Oxide's root: `plugins/`, `config/`, `data/`, `lang/`, `logs/`.
  `+rsf.pluginhost <dir>` (default `out/plugins/26139947`) points at the built host.
- To change a patch, edit it in `out/oxide-src/<repo>`, then
  `git -C out/oxide-src/<repo> diff > dotnet/oxide/patches/<repo>.patch`.

## Layers

| part | where |
|---|---|
| hostfxr boot, C ABI (`ABI_VERSION` 10), hook bitset, large sigaltstack per calling thread | `crates/rsf-plugins` (`hostfxr.rs`, `abi.rs`, `hooks.rs`, `altstack.rs`, `lib.rs`) |
| server glue: boot on the first step, frame, entry points, effects | `crates/rsf-server/src/plugins/` |
| managed driver: Oxide boot and frame, console and chat dispatch, player proxies, load report | `dotnet/RsfHost` (`Driver`, `Commands`, `Players`, `Entities`, `EntityHooks`, `Routing`, `Prefabs`, `WorldSync`, `TruthData`, `Monuments`, `LoadReport`) |

A host built for another `ABI_VERSION` refuses to boot: after a merge that raises it, rebuild the
shared host (`task plugins:build`).
| stand-in Assembly-CSharp: vanilla signatures; unimplemented members throw `Rsf.Standin.NotImpl` (logged as hits) | `dotnet/StandinGen` → `out/standin/<build>/`; hand impls in `dotnet/Standin/Impl` |

Gotchas:
- A process holds one CoreCLR, so at most one test per test binary may boot it.
- CoreCLR turns NullReferenceExceptions into SIGSEGV handled on the sigaltstack. Rust's 8 KiB
  alt stack overflows, so `PluginHost::start` installs a 1 MiB one (`altstack::ensure_large`). Only
  the starting thread has it, so call the host from that thread alone (the sim thread).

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
  groups them).
- An impl partial displaces the generated member by name or signature. Explicit interface members
  are keyed `~Name`. An impl method or property written without `virtual`/`override` drops
  vanilla's overrides of it, and the generator then gives its declaration vanilla's virtual-ness
  (`ImplVirtual.cs`), so plugin overrides compile. `report.txt` lists those and every method vanilla
  lets a subclass override that the stand-in does not (`standingen virtuals <dll> <Managed>`;
  must be empty).
- Empty facade assemblies (`facades/`) named after the merged game/engine assemblies (plus
  `System.Drawing`) satisfy plugins' `// Reference:` file check.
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
- `PlayerInventory.loot` is a `PlayerLoot` that is always empty (the open panel is not mirrored).
- `RelationshipManager.FindTeam`/`FindPlayersTeam` read the server's team (`HostApi.team`:
  id, leader, members) into one `PlayerTeam` proxy per id (`Standin/Impl/Teams.cs`); a plugin's
  edits to it stay in the proxy.
- `SingletonComponent<T>.Instance` and static `ServerInstance` properties are otherwise
  unpopulated proxies; `TOD_Sky.Instance.Cycle` follows the server's sky clock and plugin
  changes go back as `Effects.sky`; `SunriseTime`/`SunsetTime` are the server's
  (`metabolism::sun::sun_times`, a port of UpdateCelestials) (`WorldSync.cs`).
- `UnityEngine.Time` is the server's sim clock since boot (`RsfClock`, set per frame);
  `realtimeSinceStartup` too, so replays stay deterministic. Coroutines honour `WaitForSeconds`,
  `WaitUntil`, `WaitWhile` (`Yields.cs`) and wait for an `AsyncOperation` to be done.
- Player proxies and the player prefab template carry `PlayerMetabolism` and `PlayerInventory`.
  `RsfHost/PlayerSync.cs` fills them from the server once per managed call:
  - Metabolism: 13 attributes as (value, min, max), in `rsf_plugins::METABOLISM` order
    (`HostApi.metabolism`).
  - Inventory: the main/belt/wear items as `ItemInfo` (`HostApi.inventory`). The containers are
    rebuilt only when that list changed.
  `Players.RefreshAll` re-reads every connected player at frame start. `ItemManager.bpList` and
  `ItemDefinition.Blueprint` come from truth blueprints.json.
  `PersistantPlayerInfo` is not mirrored: the server has no per-player blueprint store yet.
- `GameManifest.GUIDToObject` resolves through `GUIDToPath` to the prefab template (HumanNPC loads).
- Write-back (`RsfHost/WriteBack.cs`): after every managed call, each entity proxy's position,
  flags (a player's PlayerFlags) and health are diffed against the server's last values; changes
  go out as `EntityWrite`s and apply through `plugins/writes.rs` (players: `BasePlayer.Teleport`;
  flags: `SetFlag` per bit; health: the clamped setter; metabolism values: `WRITE_METABOLISM`, which
  marks it dirty). `BasePlayer.GiveItem` and `PlayerInventory.GiveItem` queue `ItemGive`s
  (`give_split`, `note.inv`). Other field writes (item fields, PersistantPlayerInfo, skins) stay
  in the proxy.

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
  server-side calls of ported methods go through them by Harmony routing (below).

## Harmony routing

A ported method whose vanilla method a plugin patched runs the patched stand-in method, so
prefixes (skips, `ref` arguments) and postfixes run around our port:
- `rsf_plugins::sites::Site` lists the routable methods by key `Type.Method(ParamType,…)` (CLR
  names). After each frame `RsfHost/Routing.cs` reports `Harmony.GetAllPatchedMethods()` keys
  through `hook_subscribed`; a known key sets the site's `patched` bit.
- The port (e.g. `entity::antihack::teleport`) asks `plugins::route::<site>` first: unpatched, that
  is one load and branch. Patched, `PluginHost::routed` calls `Routing.Invoke`, which calls the
  stand-in method on the instance's proxy.
- The stand-in body (`dotnet/Standin/Impl/Routed.cs`, `NoInlining` so the detour holds) hands the
  arguments the prefixes left to `Bridge.Original` → `HostApi.original`. Inside its own routed
  call this runs the unrouted port (`*_unrouted`) at once, on the world the port holds; the
  instance's proxy is then refreshed, so postfixes see the result. A plugin calling the method
  itself queues the port (`Effects::calls`, applied after the call).
- A routed call inside another managed call (a hook, the original) is not routed: the port runs
  as is. Plugin position writes use `teleport_unrouted` (a field write runs no patch).
- `RouteAbi` slots per site: `plugins/route.rs` and `Routing.cs`. `ret` (f64) carries a result
  both ways. `routed` returns `None` when the managed call threw: the port then runs its body.
- A site's kind (`sites!`) decides what `original` does:
  - `Call`: inside its own routed call the port runs at once; a plugin's own call is queued.
  - `Query`: the port runs at once, also for a plugin's own call; the result goes back in `ret`.
  - `Gate`: inside its own routed call only `ret = 1` is set, and the caller then runs its own
    body. A plugin's own call is queued and rebuilt from the slots. The rebuild is lossy: an
    `EffectNetwork.Send` loses broadcast/targets; `Item.SetItemOwnership` is a no-op (the item is
    not in the world).

| site | kind | ours | top-200 patch |
|---|---|---|---|
| BasePlayer.Teleport(Vector3) | Call | `entity::antihack::teleport` | Vanish (prefix: vanished players move without the original) |
| BaseEntity.SignalBroadcast(Signal,string,Connection,string,float) | Call | `guns::broadcast::signal_broadcast_with_fallback` | Vanish (prefix: drops a vanished player's signals) |
| EffectNetwork.Send(Effect,EntityNetworkRange) | Gate | `combat::effects::send` | Vanish (prefix: hides a vanished player's effects) |
| Item.SetItemOwnership(BasePlayer,Phrase) | Gate | `item_create::set_ownership_by` | Vanish (prefix: no ownership while vanished) |
| BasePlayer.CanBeLooted(BasePlayer) | Query | `persist::sleeper_loot::can_be_looted` | Vanish (postfix: a vanished player is not lootable) |

Not routed: methods with a list or string result (`BaseNetworkable.GetConnectionsWithin`,
`Chat.GetNameColor`) and unported targets (BetterLoot's dispensers, HumanNPC's `IsBot`).

HarmonyMods: `<server>/HarmonyMods/*.dll` (the Oxide root's sibling) load at boot, before Oxide,
through vanilla's decompiled `HarmonyLoader` (`IHarmonyModHooks.OnLoaded`, `PatchAll`). Two members
differ (`Standin/Impl/HarmonyLoader.cs`): it drives the host's 0Harmony instead of a byte copy
of the install's, and `LoadAssembly` is vanilla's Cecil rename. Their patches land on stand-in
methods like a plugin's: managed callers see them, server code only at the routed sites above. Of
137 patch targets in the HarmonyMods sample (`out/modscan/src/harmony`) none repeats in more than
two mods, so routing grows per target, not per mod.

## Server call sites

| vanilla point | ours | Oxide hook |
|---|---|---|
| ConsoleSystem.Run | `console::run` → `plugins::console` (before the built-ins) | `IOnServerCommand`, then the command index; `[Info]` log lines during the call become the reply |
| ConVar.Chat.sayAs | `conn/chat_say` → `plugins::chat` (`true` = not broadcast) | `IOnPlayerChat` (`/` chat commands, bool return) |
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
  replies, chat commands, IOnPlayerChat, item lookup and the report. It skips without .NET or the
  host, and when `out/plugins` holds another branch's ABI.
- `crates/rsf-server/src/tests/plugins.rs`: two real top-50 plugins (`out/modscan/src/oxide`, from
  `tools/modscan/fetch.sh`) plus plugins of ours (timer, entity hooks, write-back, give, sunrise),
  run through the server harness. The `RsfHooks` plugin (`tests/plugins/hooks.rs`) covers CUI on
  the wire, a network-group ClientRPC, the community snapshot on join, gather (triples a pine's
  wood), a pickup it blocks, the post-hooks, and the CanBuild/OnEntityBuilt arguments.
  `tests/plugins/harmony.rs` runs Vanish's real Teleport prefix at our port (original run,
  skipped, and a plugin's own call), Vanish's gate prefixes (effect, ownership) and a CanBeLooted
  postfix. `tests/plugins/player.rs` checks the metabolism and inventory sync, a metabolism
  write-back, OnPlayerHealthChange, CanLootPlayer's bool and an OnPlayerDeath cancel.
  `tests/plugins/teams.rs`: OnTeamCreated with FindPlayersTeam, an OnTeamLeave cancel, the disband
  pair, CanMoveItem refusing a player's and a loot item's move. `tests/plugins/world.rs`:
  `Physics.Raycast`/`OverlapSphere`/`PhysicsScene` against the server's ray, `NavMesh` without a
  navmesh, `serverEntities` Find/enumeration, `CreateEntity`+`Spawn`, both outbound HTTP paths
  failing locally, and the sample HarmonyMod (`dotnet/HarmonyModSample`, built by
  `plugins:build` into `<host>/testmods`) loaded with its prefix answering. Skips on another ABI. A worktree's own host:
  `RSF_PLUGIN_HOST=out/x/host`. Run by hand, the test binary needs libsteam_api.so:
  `LD_LIBRARY_PATH=<build_directory>/<profile>/build/steamworks-sys-*/out` (`build_directory` from
  `cargo metadata --format-version 1 --no-deps`, under `/srv/agents/cache/cargo/`;
  `tools/fixgate.sh` sets it).
- `task modscan:load` (background, ~3 min) runs the `plugin-load` binary. It loads each top-50
  plugin in its own process, with OnServerInitialized, a player joining, waking
  (OnPlayerSleepEnded) and chatting, and 30 frames. Its world (`plugin-load/world.rs`) holds only a
  fresh server's important entities (EnvSync, net_global, tree_manager); terrain, physics and
  navmesh reads come back empty. Output is `out/modscan/load.md` + `load.json`: status per plugin
  (ok | degraded | compile | failed | crash), ranked blocking stand-in members, and compile errors.
  `-- --only <Name>` runs one plugin. Wider sets: `TOP=200 tools/modscan/fetch.sh` (resumable,
  into `out/modscan/src/oxide-top200`), then `task modscan:load PLUGINS=out/modscan/src/oxide-top200`.
  Loading one plugin at a time fails plugins that depend on another (ImageLibrary, ZoneManager,
  Clans), and a first-run "configuration file is corrupt" notice counts as degraded.
  Last top-200 run (fix-plugins10, ABI 10): 156 load, ok 149; no degraded plugin is a stand-in
  gap (open gaps by corpus rank: `research/plugins-handover.md`).
- Some plugins also fail against vanilla 26139947, because they were written for older builds:
  - `SetFlag` on entities;
  - `Pool.FreeList`;
  - `NPCTalking.ConversationHost`;
  - `string.IsNullOrEmpty` extension misuse.

  These count as compile failures and are not stand-in gaps.
