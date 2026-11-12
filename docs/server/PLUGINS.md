# Oxide/uMod plugins

`+rsf.plugins <dir>` runs real Oxide (built from source) and unmodified uMod `.cs` plugins inside
rsf-server. CoreCLR is embedded through hostfxr and runs in-process on the sim thread. It is off by
default: without the flag there is no `Plugins` resource, and every entry point returns at its first
lookup. Design and boot recon: `research/12-mod-compat.md`, `research/plugins-oxide-recon.md`. State
and next steps: `research/plugins-handover.md`.

## Build and run

- `task plugins:build` builds `out/plugins/<build>/`:
  - `dotnet/oxide/fetch.sh` clones Oxide.Common, Core, CSharp and Rust at pinned commits into
    `out/oxide-src/` and applies `dotnet/oxide/patches/*.patch`. Oxide is never vendored.
  - `task standin` generates the stand-in Assembly-CSharp.
  - `dotnet/RsfHost` is compiled.
- `+rsf.plugins <dir>` is Oxide's root: `plugins/`, `config/`, `data/`, `lang/`, `logs/`.
  `+rsf.pluginhost <dir>` (default `out/plugins/26139947`) points at the built host.
- To change a patch, edit it in `out/oxide-src/<repo>`, then
  `git -C out/oxide-src/<repo> diff > dotnet/oxide/patches/<repo>.patch`.

## Layers

| part | where |
|---|---|
| hostfxr boot, C ABI (`ABI_VERSION`), hook bitset, large sigaltstack per calling thread | `crates/rsf-plugins` (`hostfxr.rs`, `abi.rs`, `hooks.rs`, `altstack.rs`, `lib.rs`) |
| server glue: boot on the first step, frame, entry points, effects | `crates/rsf-server/src/plugins/` |
| managed driver: Oxide boot and frame, console and chat dispatch, player proxies, load report | `dotnet/RsfHost` (`Driver`, `Commands`, `Players`, `Entities`, `EntityHooks`, `Prefabs`, `WorldSync`, `TruthData`, `LoadReport`) |
| stand-in Assembly-CSharp: vanilla signatures; unimplemented members throw `Rsf.Standin.NotImpl` (logged as hits) | `dotnet/StandinGen` → `out/standin/<build>/`; hand impls in `dotnet/Standin/Impl` |

Gotchas:
- A process holds one CoreCLR, so at most one test per test binary may boot it.
- CoreCLR turns NullReferenceExceptions into SIGSEGV handled on the sigaltstack. Rust's 8 KiB
  alt stack overflows, so `PluginHost::start` installs a 1 MiB one (`altstack::ensure_large`). Only
  the starting thread has it, so call the host from that thread alone (the sim thread).

Stand-in generation rules:
- Every field is a real field with vanilla's initializer (decompiled in-process by
  ICSharpCode.Decompiler, `StandinGen/Bodies.cs`); a non-literal initializer runs under
  `NotImpl.Init`, so one that throws leaves the field default. Auto-properties and field-like
  events are data on every type.
- Plain data types (`TypeSelection.RunsVanilla`: game types not derived from `UnityEngine.Object`)
  run vanilla's decompiled ctors, methods, accessors and static ctor. `UnityEngine.Object` types
  throw, except members whose IL only reaches the BCL, data types, impls or other such members
  (`Purity.cs`: PrefabName, HasFlag, health getters…).
- A decompiled body that fails to compile falls back to the throwing body (`report.txt` counts and
  groups them).
- An impl partial displaces the generated member by name or signature. Explicit interface members
  are keyed `~Name`.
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
- `SingletonComponent<T>.Instance` is an unpopulated proxy for every T; `TOD_Sky.Instance.Cycle`
  follows the server's sky clock and plugin changes go back as `Effects.sky` (`WorldSync.cs`).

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

## Entity hooks

`plugins/hooks.rs`, one function per hook. Each starts with its `subscribed` bit, so a site costs
one load and branch when no plugin listens (plugins off: never set; no resource, query or draw is
added). Effects are queued and applied by the next `plugins::frame`, never inside a spawn, kill or
hit. During every managed call the host is out of `Plugins` and `plugins/view.rs` serves world
reads (entities by net id, `TOD_Sky.Cycle`); a hook reached from inside a call is skipped.

| vanilla point | ours | hook, semantics |
|---|---|---|
| BaseNetworkable.Spawn end | `Networkable` on_add notes it; fires at its `send_network_update_immediate`, else its kill or the step's end | `OnEntitySpawned` |
| BaseNetworkable.Kill start | `entity::kill::kill_mode` | `OnEntityKill`; non-null cancels |
| BaseCombatEntity.Hurt start (non-players) | `combat::hurt::base_hurt` | `OnEntityTakeDamage` via `IOnBaseCombatEntityHurt`; non-null cancels, scaled damage is used |
| BasePlayer.Hurt start | `combat::player::hurt` | `OnEntityTakeDamage` via `IOnBasePlayerHurt`; as above |
| BaseCombatEntity.Die (alive) | `combat::hurt::die` (initiator = `lastAttacker`), `combat::wounded::base_die` | `OnEntityDeath` |
| BasePlayer.StartSleeping | `entity::respawn::start_sleeping`, `persist::sleeper::on_disconnected` | `OnPlayerSleep` |
| BasePlayer.EndSleeping end | `entity::player::end_sleeping` | `OnPlayerSleepEnded` |
| BasePlayer.RespawnAt end | `entity::respawn::respawn_at` | `OnPlayerRespawned` |

Not covered: bespoke damage paths that bypass `base_hurt` (patrol heli, decay ticks, horse
decay, figurines) and entities loaded from a save (the host boots after the load).
A plugin's `TOD_Sky.Cycle` write lands on `TodClock` (`plugins/effects.rs`).

Plugin output comes back as `Effects` (`plugins/effects.rs`):
- chat: Oxide.Rust's raw `chat.add 2 0`, to one player or broadcast;
- client console commands;
- server console lines;
- replies.

Boot info lines feed stand-in data: `server.*` convars and `rsf.truth`. From the truth dir,
`TruthData` loads `items.json` into ItemManager and `stringpool.json` into StringPool.

## Tests and tooling

- `crates/rsf-plugins/tests/host.rs`: boots Oxide with one plugin of ours and checks console
  replies, chat commands, IOnPlayerChat, item lookup and the report. It skips without .NET or the
  host, and when `out/plugins` holds another branch's ABI.
- `crates/rsf-server/src/tests/plugins.rs`: two real top-50 plugins (`out/modscan/src/oxide`, from
  `tools/modscan/fetch.sh`) plus a timer plugin of ours, run through the server harness.
- `task modscan:load` (background, ~3 min) runs the `plugin-load` binary. It loads each top-50
  plugin in its own process, with OnServerInitialized, a player joining and chatting, and 30
  frames. Output is `out/modscan/load.md` + `load.json`: status per plugin
  (ok | degraded | compile | failed | crash), ranked blocking stand-in members, and compile errors.
  `-- --only <Name>` runs one plugin.
- Some plugins also fail against vanilla 26139947, because they were written for older builds:
  - `SetFlag` on entities;
  - `Pool.FreeList`;
  - `NPCTalking.ConversationHost`;
  - `string.IsNullOrEmpty` extension misuse.

  These count as compile failures and are not stand-in gaps.
