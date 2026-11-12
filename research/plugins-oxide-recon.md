# Oxide recon: building and booting Oxide from source on CoreCLR (net9)

Sources: `out/oxide-src/<repo>` (blobless clones, `master`); paths below are relative to it. Reference binaries:
`out/modscan/ref/oxide/*.dll` (Oxide.Rust 2.0.7900 release).

## 1. Repos, commits, licenses, size

The release builds from `master`. `develop` is ahead (ZString logging, System.Text.Json compiler IPC) and does
not match the shipped DLLs.

| repo | commit (master) | how matched | license | size / *.cs / LOC |
|---|---|---|---|---|
| Oxide.Core | e29afa6 (2026-11-05) | = DLL InformationalVersion `2.0.4156+e29afa6` | MIT | 676K / 66 / 14982 |
| Oxide.Common | a9da442 (2025-12-17) | = DLL `2.0.39+a9da442` | MIT | 68K / 7 / 353 |
| Oxide.CSharp | 8c599ee (2025-03-21) | HEAD; DLL 2.0.4149 has no hash, and no STJ/ZString strings, so not develop | MIT | 340K / 44 / 5535 |
| Oxide.Rust | 5a033c3 (2026-11-07) | tag `2.0.7900` = DLL `+5a033c3` | MIT | 2.0M / 20 / 6441 |
| Oxide.Unity | 66958e6 (2022-06-10) | HEAD (DLL 2.0.3777) | MIT (+ proprietary `src/Dependencies/UnityEngine.dll`) | 1.7M / 6 / 337 |
| Oxide.References | b606b53 (2022-06-09) | HEAD (DLL 2.0.3780) | **no LICENSE**; `licenses/`: Newtonsoft MIT, protobuf-net Apache-2.0, Mono LGPL-2.0 | 31M / 0 (binaries) |
| Oxide.MySql | 611f50e | = DLL `+611f50e` | MIT | 648K / 4 |
| Oxide.SQLite | fbd3f8e | HEAD (DLL 2.0.3804) | MIT | 5.2M / 4 |

- Every MIT `LICENSE` says "(c) 2013-2020 Oxide Team and Contributors"; SPDX `MIT`. MySql/SQLite are only bundled
  (`Oxide.Rust.csproj:30-31`, `Game.targets:35-36`); no code uses them. `Oxide.Rust/resources/Rust.opj` = `out/modscan/ref/Rust.opj`.

## 2. Projects, references, net9 blockers

Oxide's own packages come from MyGet `https://www.myget.org/f/oxide/api/v3/index.json` (`*/nuget.config`, still
live) at `2.0.*`. Replace them with ProjectReferences.

- **Common/Core/CSharp**: TFMs net35;net40;net45;net46;net48;netstandard2.0;2.1. Packages: Common = References +
  PolySharp 1.15.0 (build-only); Core = Lib.Harmony 2.3.1.1 + Common + References; CSharp = Core + Common + References.
- **Unity**: net35. Packages References, Core, plus `UnityEngine` HintPath. Dropped (§ 6).
- **Rust**: net48. Packages: References/Core/CSharp/MySql/SQLite/Unity. References from the game Managed dir:
  Assembly-CSharp(-firstpass), BoomlagoonJSON, Facepunch.{Console,Network,Rcon,Sqlite,System,Unity,UnityEngine},
  Fleck, Rust.{Clans,Clans.Local,Data,Global,Platform.Common}, UnityEngine{,.CoreModule,.PhysicsModule,
  .TextRenderingModule,.UI}, Facepunch.Steamworks.{Posix|Win64} (`Oxide.Rust.csproj:33-60`).
- **Oxide.References** is a binary bundle with no source. `AfterBuild` (`Oxide.References.csproj:34-52`) runs
  ILRepack over Mono.Cecil 0.9.6.4(+Rocks), websocket-sharp (WebSocketSharpFork 1.0.4) and
  `Dependencies/any/{Mono.Posix 2.0, Newtonsoft.Json 8.0.0.0 (net35 build), protobuf-net 2.0.0.668}`. It also
  packs Mono BCL extras and native `libMonoPosixHelper.so`. Shipped DLL namespaces: Mono.Cecil*, ProtoBuf*,
  Newtonsoft.Json*, WebSocketSharp*, Mono.Unix*.
- **Gotcha: extern alias.** The Oxide.References reference gets `<Aliases>References</Aliases>` (target
  `ChangeAliasesOfStrongNameAssemblies`). Sources use `extern alias References; using References::Newtonsoft.Json;`
  (Cecil, Newtonsoft, ProtoBuf, WebSocketSharp, Mono.Unix). Our build must keep the alias.
- Blockers / skips: `netfx.props` (NETFramework ref assemblies, Mono path override): drop. `git name-rev` target:
  harmless. No signing. Oxide.Rust `Game.targets` BeforeBuild = `pwsh ../Steam.ps1` (downloads DepotDownloader,
  de4dot, **OxidePatcher.exe**, fetches the game, patches Managed with Rust.opj; AfterBuild bundles): skip all.
  `FSWatcher.cs:85,137` `[PermissionSet]` (`#if !NETSTANDARD`): add System.Security.Permissions 9.0.0 or define NETSTANDARD.
- **Build probe** (scratch, net9.0, RollForward=Major, globbing `*/src/**/*.cs`, shipped Oxide.References.dll
  with alias): Common, Core and CSharp **build clean**; the only fix was System.Security.Permissions.
  Oxide.Rust against vanilla 26139947 Managed + `out/modscan/ref/oxide-patched/Assembly-CSharp.dll` shows only
  game-side errors: `ConsoleSystem.Index.All` setter (private in vanilla, public via the Oxide patch; the
  all-public stand-in covers it), `ReadOnlySpan<>` expected in mscorlib (stand-in must retarget to net9 refs),
  and Rust.Data version skew. No CoreCLR source blockers.
- Runtime risks of the shipped (net48) Oxide.References: Mono.Posix needs `libMonoPosixHelper`, used only by
  `FSWatcher.cs:93` (symlinked plugins) and `CompilerService.cs:648-659`; websocket-sharp only if Rcon.Enabled
  (default false, `RemoteConsole.cs:30`); Newtonsoft 8 (net35) and protobuf-net 2.0 on CoreCLR: verify.
  Cleaner: our own net9 `Oxide.References` (ILRepack Newtonsoft 13, protobuf-net 2.4, Cecil 0.11, netstandard
  websocket-sharp) and patch out the 2 Mono.Unix sites.
- Lib.Harmony 2.3.1.1 ships net8.0 at most; only `[AutoPatch]` needs it (`CSPlugin.cs:153`). Use a .NET 9/10-capable release (verify) or stub it.

## 3. Boot sequence

Patched sites in Rust.opj: 774 Simple, 95 Modify, 1 InitOxide. Injected fields:
`BasePlayer.IPlayer : Oxide.Core.Libraries.Covalence.IPlayer`, `AutoTurret.consumptionAmount`,
`SprayCanSpray.splashThreshold`, `TimeWarning.Placeholder`.

| vanilla site (opj) | call | handled by |
|---|---|---|
| `Bootstrap.Init_Tier0` @84 (InitOxide) | `Interface.Initialize()` | OxideMod.Load |
| `Bootstrap.StartupShared` @0 | `InitLogging` | UnityCore (`UnityCore.cs:27`) |
| `ConsoleSystem.UpdateValuesFromCommandLine` @0 | `IOnRunCommandLine` | `RustHooks.cs:641`: runs `Facepunch.CommandLine.GetSwitches()` via ConsoleSystem.Run, returns false (skips vanilla) |
| `ServerMgr.Initialize` @0 | `OnServerInitialize` | plugins |
| `Facepunch.RCon.Initialize` | `IOnRconInitialize` | `RustHooks.cs:634` |
| `TerrainMeta.PostSetupComponents` @19 | `OnTerrainInitialized` | plugins |
| `ServerMgr.OpenConnection` @111 | `IOnServerInitialized` | `RustCore.cs:153`: Analytics.Collect, then `CallHook("OnServerInitialized", true)` |
| `ServerMgr.DoTick` @0 | `OnTick` | plugins (every server tick) |
| Unity `Update` | `OxideMod.OnFrame(Time.deltaTime)` | `UnityScript.cs:57-61` (every frame) |
| `SaveRestore.DoAutomatedSave` | `OnServerSave` | `RustCore.cs:176` |
| `ServerMgr.Shutdown` | `IOnServerShutdown` | `RustCore.cs:186`: OnServerShutdown, `Oxide.OnShutdown()` |

`Interface` cctor creates `OxideMod` (`Interface.cs:22`). `Initialize()` calls Load once (`:32-41`).
`OxideMod.Load` (`OxideMod.cs:132-294`) does, in order:

1. `RootDirectory = Environment.CurrentDirectory`; `InstanceDirectory = Root/oxide`, overridable by
   `+oxide.directory "server/{server.identity}/oxide"` (`CommandLine.cs:120`); also `web.ip`, `rcon.port`,
   `rcon.password`, `nolog`. All from `Environment.GetCommandLineArgs()` (`:157`): **verify under hostfxr**;
   otherwise set the cwd first, or patch Load.
2. `ExtensionDirectory = dirname(Oxide.Core Assembly.Location)` (`:168`). It throws if empty, so **load
   Oxide.Core from a file path**.
3. Creates `config/ data/ lang/ logs/ plugins/` and `oxide.config.json`.
4. RootLogger = CompoundLogger + RotatingFileLogger. If `Interface.DebugCallback` is set before Initialize, it
   adds a CallbackLogger (`:237-242`). That is our cheapest sink.
5. Creates PluginManager and ExtensionManager. Registers libs Covalence, Global, Lang, Permission, Plugins, Time,
   Timer, WebRequests (`:251-262`).
6. `LoadAllExtensions(ExtensionDirectory)` (`ExtensionManager.cs:295`): glob `Oxide.*.dll` (`:22`) minus
   Core/References/Common; order core list (CSharp, MySql, SQLite, Unity…) → game list (Oxide.Rust…) → others.
   Reuse the same-named AppDomain assembly (`:130-142`), else `Assembly.Load(bytes)` (`:149`). First exported
   `Extension` subtype → `Activator.CreateInstance(t, manager)` (`:173`) → `Load()`; then `OnModLoad()` for each (`:367`).
7. `covalence.Initialize()`: GetTypes over **all** AppDomain assemblies for one `ICovalenceProvider`
   (`Covalence.cs:81-151`; the stand-in must not throw on GetTypes). Then RemoteConsole (no-op by default).
   With no engine clock, falls back to a Stopwatch (`:272`).
8. `ext.LoadPluginWatchers(PluginDirectory)`. CSharp creates an `FSWatcher(*.cs)`.
9. `LoadAllPlugins(init:true)` (`:378-430`): core plugins first (`Activator` + `PluginLoaded`), then
   `ScanDirectory` → `LoadPlugin`, then **busy-waits** `Sleep(25); OnFrame(Δ)` until async compiles finish
   (blocks the caller). Sets `isInitialized`; extension/plugin `OnFrame` runs only after that (`:731`).

Extensions we need: **CSharpExtension** (loader + `Oxide.OnFrame(OnFrame)` → plugin `OnFrame`,
`CSharpExtension.cs:67-74`; on Unix its ctor writes `Oxide.References.dll.config` into ExtensionDirectory, `:55`)
and **RustExtension** (`RustExtension.cs:112`: libs Rust/Command/Item/Player/Server, RustPluginLoader with
CorePlugins = RustCore; `OnModLoad` adds DefaultReferences to `CSharpPluginLoader.PluginReferences`, `:135`).

Tick and threading: `OxideMod.OnFrame(dt)` (`:701`) runs the NextTick queue, `Timer.Update(dt)` (`Timer.cs:387`),
then (after init) extension onFrame callbacks. Clock: `Interface.Oxide.RegisterEngineClock(Func<float>)` (`:784`),
callable before Initialize. Oxide is single-threaded (sim thread); compile prep and Cecil patching use the
ThreadPool and return via NextTick.

Hook dispatch: `Interface.CallHook` → `OxideMod.CallHook` (`OxideMod.cs:665`) → `PluginManager.CallHook`
(`PluginManager.cs:235`, dict lookup under a lock; null if no subscribers) → `Plugin.CallHook` (`Plugin.cs:248`,
timing, try/catch) → `CSPlugin.OnCallHook` (`CSPlugin.cs:203`, HookCache by arg types) → `CSharpPlugin.InvokeMethod`
(`:383`: Cecil `DirectCallHook`, else reflection). Last non-null return wins; differing returns log a conflict.

**Subscription tracking (bitset feed):**
- Storage: `PluginManager.hookSubscriptions : IDictionary<string, HookSubscriptions{IList<Plugin> Plugins, CallDepth,
  PendingChanges}>` (`PluginManager.cs:34-48,74`). `Plugins` changes at exactly 4 sites: `SubscribeToHook`
  (`:164`, Add `:191`), `UnsubscribeToHook` (`:201`, Remove `:225`), `RemovePlugin` (`:127-136`),
  `ProcessHookChanges` (`:333`, deferred while CallDepth>0). Patch those 4 to raise
  `HookSubscriberPresenceChanged(string hook, bool any)` on Count 0↔1; map name → bit, ignore unknown names.
- Who subscribes: `CSPlugin.HandleAddedToManager` (`CSPlugin.cs:117-126`) subscribes every `Hooks` key. Keys are
  `[HookMethod]`s (`:84-111`) **plus every non-public instance method declared on the plugin class**
  (`CSharpPlugin.cs:220-266`), so helper names subscribe too. Plugin API: `Plugin.Subscribe/Unsubscribe`
  (`Plugin.cs:191,197`).
- `IOn*`/`ICan*` are refused for non-core plugins (`PluginManager.cs:166,203`). RustCore always holds those
  bits, so gate an I-hook on the public hooks it forwards to, or always call it.

## 4. Oxide.CSharp: separability and minimal set

Flow:
1. `CSharpPluginLoader.Load` (`:100,181`) → `CompilableFile.Compile` → NextTick `CompileAssembly` (`:279`).
2. `CompilerService.Compile` (`CompilerService.cs:523`) → `Compilation.Prepare` (ThreadPool, `Compilation.cs:105`)
   → `EnqueueCompilation` (`:533`).
3. That builds `CompilerData{SourceFiles, ReferenceFiles(bytes), Preprocessor, Version=Preview, Library}` and
   pipes it to an external `Oxide.Compiler` downloaded from `downloads.oxidemod.com` (`:29`).
4. Result → `Compilation.Completed(bytes)` (`Compilation.cs:60`) → `CompilablePlugin.LoadPlugin`
   (`CompilablePlugin.cs:22-110`): `CompiledAssembly.LoadAssembly` (`CompiledAssembly.cs:46`; Cecil
   DirectCallMethod patch, then `Assembly.Load(bytes)` `:75`) → `GetType("Oxide.Plugins.<Name>")` →
   `Activator.CreateInstance` → `SetPluginInfo(name, path)` (`CSharpPlugin.cs:272`, needs `[Info]`) → set
   `Watcher`/`Loader` → `Interface.Oxide.PluginLoaded(plugin)`.

Directives (`Compilation.PreparseScript`, `Compilation.cs:207`):
- `// Requires: X` (`:267`): X.cs must exist; it is co-compiled, or its compiled assembly is referenced.
- `// Reference: Asm` (`:287`): ExtensionDirectory/Asm.dll; `Assembly.Load` plus its references. Oxide.*,
  Newtonsoft and protobuf-net are ignored.
- `using Oxide.(Core|Ext|Game).X` (`:305`) is an implicit reference. `Oxide.Ext.*` falls back to
  `plugins/include/Ext.X.cs` (`:331`). The class name must equal the file name.
- Default refs: `PluginReferences` (`CSharpPluginLoader.cs:17`: mscorlib, Oxide.Core, Oxide.CSharp, Oxide.Common,
  System, System.Core, System.Data, System.Xml), plus Rust DefaultReferences, plus everything referenced by
  core/game extensions (`OnModLoaded :48`). Read from Extension/RootDirectory (`Compilation.cs:115-140`).
- Preprocessor (`Precheck :111`): OXIDE, OXIDEMOD, RUST, RUST_<BRANCH>, RUST_<ver>(_<BRANCH>), extension and
  config directives, OXIDE_PUBLICIZED.

Plugin wiring: `[PluginReference]` fields/props are collected in the ctor (`CSharpPlugin.cs:242-247`), set in
`HandleAddedToManager`, refreshed on plugin add/remove, nulled on unload (`:308-375`). Order: `Init`
(`CSPlugin.cs:131`) then `Loaded`. `[ConsoleCommand]`/`[ChatCommand]`/`[OnlinePlayers]`: `RustPlugin.cs:18-79`;
`[Command]`/`[Permission]`: `Covalence/Plugin.cs:79-104`.

Separability: CSharpPlugin needs only CSPlugin, PluginTimers, FSWatcher and LogEvent. `Watcher` must be non-null
(`:314,357` dereference it). CompilablePlugin appears only in the InvalidProgramException dump path (`:425`).
Minimal own loader: `Activator.CreateInstance → SetPluginInfo → Watcher/Loader → Interface.Oxide.PluginLoaded`,
plus LoadedPlugins/LoadingPlugins/PluginErrors.

Recommended smallest diff: keep everything except `CompilerService.cs`, and rewrite that: `Installed => true`
(gates ScanDirectory, `CSharpPluginLoader.cs:81`); keep Precheck; `EnqueueCompilation` → in-process Roslyn over
SourceFiles + `MetadataReference.CreateFromImage(ReferenceFiles)`, `LanguageVersion.Preview`, then
`compilation.Completed(bytes)`; map diagnostics to `plugin.CompilerErrors` as `OnMessage` does (`:357-430`).
Drop ObjectStream/*, Patching/* (publicizer moot with an all-public stand-in; stub `CompilerFile.cs:36
Patcher.Run` to identity) and the Oxide.Compiler download.

What we can't keep:
- The Cecil 0.9.6 DirectCallMethod patch (`CompiledAssembly.cs:89-180`): its `AssemblyResolver` reads
  `ExtensionDirectory/mscorlib.dll` (`AssemblyResolver.cs:16`). That throws, and the code falls back to the raw
  assembly (`:177`, reflection dispatch). Fine at first; re-enable with Cecil 0.11 later for speed.
- ALC gotcha: on CoreCLR `Assembly.Load(byte[])` puts each assembly in an anonymous ALC that resolves
  dependencies from the **Default ALC** (verify). So Oxide.Core/CSharp/Rust and the stand-ins must be in Default:
  use hostfxr `hdt_load_assembly` / `get_function_pointer`, **not** `load_assembly_and_get_function_pointer`
  (isolated → duplicate Oxide.Core, type-identity breaks). Preload Oxide.CSharp/Oxide.Rust from file so
  ExtensionManager reuses them. No unload; reloads leak, as on Mono.

## 5. Oxide.Rust on the boot path

Members touched up to OnServerInitialized (from IL of the shipped DLL, boot methods only):
- **Facepunch.Console**: `ConsoleSystem.Command` ctor + Name/Parent/FullName/ServerUser/ServerAdmin/Client/
  ClientInfo/Variable/Call; `ConsoleSystem.Index.Server.Dict`/`GlobalDict` (keys via `Facepunch.StringView`
  implicit op) and the `Index.All` **setter**, reached from RustCore.Init's 15 `AddCovalenceCommand` →
  `RustCommandSystem.RegisterCommand` (`:103-240`); `ConsoleSystem.Run`, `Option.Unrestricted/PrintOutput` (IOnRunCommandLine).
- **Facepunch.System**: `CommandLine.GetSwitches`, `ListHashSet<T>`, `Pool`, `StringExtensions.SplitQuotesStrings`.
  **Facepunch.Unity**: `BuildInfo.Current.Build.Number` (RustServer.Version, read in RustCore.Init).
- **Assembly-CSharp**: `World.SaveFileName` (RustServer ctor → `SaveInfo.Create`, `RustServer.cs:136`),
  `ConVar.Server.{ip,port,hostname}`, `BasePlayer.activePlayerList/sleepingPlayerList`, `BasePlayer.IPlayer`
  (injected), `UnityEngine.ArgEx.Player(Arg)`, `ConVar.Chat.ChatChannel`. **Facepunch.Steamworks**:
  `SteamServer.GameTags` (only if we fire OnServerInformationUpdated).
- **UnityEngine**: `Object.op_Equality/op_Inequality/op_Implicit` in IOnPlayerChat, IOnServerCommand,
  TryRunPlayerCommand and the RegisterCommand lambda. **Hand-implement as an "entity alive" check.** Oxide.Core
  on boot: Permission, Lang, ProtoStorage (`oxide.covalence.data`), Timer.

Phone-home to disable: `Analytics.Collect` → google-analytics (`Analytics.cs:17`, called at `RustCore.cs:157`);
its Identifier hits **api.ipify.org** unless `ConVar.Server.ip` is a public IPv4 (`RustServer.cs:56`);
`RemoteLogger` → sentry.io (`RemoteLogger.cs:19`); GitHub releases check (commands only).

Console commands:
- Registration: `Command.AddConsoleCommand` (`Command.cs:181,192`), `[ConsoleCommand]`, and covalence
  `RegisterCommand` all write a `ConsoleSystem.Command` into `Index.Server.Dict[fullName]` (+GlobalDict for
  `global.`) and rebuild `Index.All` (`Command.cs:270-276`, `RustCommandSystem.cs:233-239`). A same-named vanilla
  command is wrapped (`OriginalCallback = rustCommand.Call`, `Command.cs:266`); convars are refused. Vanilla:
  `ConsoleSystem.Internal(Arg)` calls `IOnServerCommand`@5 and exits on bool, then `cmd.Call(arg)`.
- **Our entry point** per console line (stdin, RCON, client ConsoleMessage): build `ConsoleSystem.Arg` (Option,
  cmd, FullString/Args; Connection null for server; capture ReplyWith) → `r = CallHook("IOnServerCommand", arg)`,
  stop if `r is bool` (`RustHooks.cs:664`: null for chat.*, true when blocked) → if `Index.Server.Dict` has it,
  `cmd.Call(arg)`, else our native command. To let plugins override built-ins, put our commands in Dict with
  `Call` routing back to Rust. Arg needs Connection, cmd.FullName, `ArgEx.Player()`, HasArgs, Args/GetString…,
  IsAdmin, IsRcon, ReplyWith. RCON also fires `IOnRconMessage(IPAddress, string)` (`RustHooks.cs:596`).

Chat:
- Vanilla `ConVar.Chat.sayAs` calls `IOnPlayerChat(ulong userId, string username, string text, ChatChannel ch, BasePlayer player)`;
  if the result is bool, it returns it (decompiled patched DLL).
- `RustCore.IOnPlayerChat` (`RustHooks.cs:341`): empty → true. ChatPrefix (default "/", `CommandHandler.cs:34`) →
  `TryRunPlayerCommand` (`:378`): OnPlayerCommand/OnUserCommand, then `Covalence.CommandSystem.HandleChatMessage(IPlayer, str)`,
  then `cmdlib.HandleChatCommand(BasePlayer, cmd, args)` (`:420`); returns false. Otherwise OnPlayerChat +
  OnUserChat (OnPlayerOfflineChat if not connected). No IOnPlayerCommand exists in 2.0.7900.
- **Our entry point**: before broadcast, call `CallHook("IOnPlayerChat", userId, name, text, channel, player)`;
  stop if the result is bool. Needs BasePlayer (IsConnected, IPlayer, userID, displayName, net.connection).

## 6. Unity dependence

- **Oxide.Unity** is all Unity: UnityExtension (`Application.unityVersion`, `RegisterEngineClock`,
  `UnityScript.Create`), UnityScript (MonoBehaviour; `Update → OnFrame(Time.deltaTime)`; `logMessageReceived` →
  RemoteLogger; OnApplicationQuit → OnServerShutdown + `OnShutdown`), UnityCore (InitLogging → `AddLogger` +
  `DisableCache`), UnityLogger (`Debug.Log*`).
- **Oxide.Unity can be dropped entirely**; nothing references it. Our host does:
  `Interface.DebugCallback = sink` (or `RootLogger.AddLogger` + `DisableCache()`) → `RegisterEngineClock` →
  `Interface.Initialize()` → per frame `Oxide.OnFrame(dt)`, per tick `CallHook("OnTick")` → on shutdown
  `CallHook("IOnServerShutdown")`.
- **Oxide.Rust** Unity use (IL): `UnityEngine.Object` ==/!=/bool (RustCore I-hooks, RustPlayer getters,
  Player.Ban/Rename/IsSleeping); Vector3/Quaternion/Transform (Player.Position/Teleport/DropItem,
  RustPlayer.Position, ForcePlayerPosition); MonoBehaviour (SendReply, Rename); `Debug.LogError/LogWarning`
  (SendError/SendWarning); Color (CuiHelper); enums only, for RustCui JSON (TextAnchor, VerticalWrapMode,
  UI.Image.Type, ContentSizeFitter.FitMode, ScrollRect.MovementType, InputField.LineType,
  GridLayoutGroup.{Corner,Axis,Constraint}). The stand-in must make these real: Object operators, vector/color
  math, Debug → our logger, exact enum values.
- Oxide.Core/CSharp: no Unity.
