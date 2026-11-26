# Oxide/uMod plugins

`+rsf.plugins <dir>` runs real Oxide (built from source) and unmodified uMod `.cs` plugins inside
rsf-server. CoreCLR is embedded through hostfxr and runs in-process on the sim thread. It is off by
default: without the flag there is no `Plugins` resource, and every entry point returns at its first
lookup. Design and boot recon: `research/12-mod-compat.md`, `research/plugins-oxide-recon.md`. State
and next steps: `research/plugins-handover.md`.

Parts:
- `PLUGINS-PROXIES.md` — what the stand-in serves from the server's world: proxies (entities,
  terrain, physics, spawns, players, containers, write-back) and the network/CUI path.
- `PLUGINS-HARMONY.md` — Harmony routing of ported methods, HarmonyMods, plugin-call sites.
- `PLUGINS-HOOKS.md` — Oxide entity hooks at our ports of their vanilla call points.
- `PLUGINS-SOAK.md` — load check, runtime soak, the vanilla+Oxide reference run.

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
    the same game build skips it. The compile is deterministic (same
    inputs, byte-identical stand-in).
  - `dotnet/RsfHost` is compiled.
- `task plugins:build STANDIN=out/x/standin PLUGINHOST=out/x/host` (and `modscan:load PLUGINHOST=…
  LOADOUT=…`) builds a worktree's own host instead of the shared `out/plugins/<build>`.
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
| stand-in Assembly-CSharp: vanilla signatures; unimplemented members throw `Rsf.Standin.NotImpl` (logged as hits) | `dotnet/StandinGen` → `out/standin/<build>/`; hand impls in `dotnet/Standin/Impl` |

Gotchas:
- A host built for another `ABI_VERSION` refuses to boot: after a merge that raises it, rebuild the
  shared host (`task plugins:build`).
- A process holds one CoreCLR, so at most one test per test binary may boot it.
- CoreCLR turns NullReferenceExceptions into SIGSEGV handled on the sigaltstack. Rust's 8 KiB
  alt stack overflows, so every call into the host (`with_view`) installs a 1 MiB one on its thread
  (`altstack::ensure_large`): the host boots in `Sim::new` and runs on the sim thread.

## Stand-in generation rules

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
- Proxies and the other served members: `PLUGINS-PROXIES.md`.

## Harmony routing

See `docs/server/PLUGINS-HARMONY.md` § Harmony routing.

## Plugin calls

See `docs/server/PLUGINS-HARMONY.md` § Plugin calls.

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

## Entity hooks

Spawn, kill, damage, loot, gather, build, teams…: see `docs/server/PLUGINS-HOOKS.md`.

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

## Effects and boot data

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
- Load check (`task modscan:load`), runtime soak (`task plugins:soak`) and the vanilla+Oxide
  reference (`tools/oxide-ref/`): `docs/server/PLUGINS-SOAK.md`.
