# Oxide plugin host: phase 1 handover (2026-11-12)

Branch `fix-plugins`, worktree `/srv/agents/work/rf-plugins`. Oxide recon (boot sequence, hook dispatch,
subscription storage, CSharp separability): `research/plugins-oxide-recon.md`.

## State

| part | where | state |
|---|---|---|
| hostfxr embedding, C ABI, hook bitset | `crates/rsf-plugins` (`hostfxr.rs`, `abi.rs`, `hooks.rs`, `lib.rs`) | works: CoreCLR boots in-process in 0.06 s (hdt_load_assembly into the default ALC + `APP_PATHS`); console call + reply round-trips (verified with the stub driver) |
| server integration | `crates/rsf-server/src/plugins/` + `config.rs`, `sim.rs` (boot on first step, frame, shutdown), `console::run` (plugins first), `chat_say::say_as` (`/` lines), `persist::save_now` (OnServerSave) | compiles, clippy clean; every entry returns at the first resource lookup when `+rsf.plugins` is unset |
| stand-in generator | `dotnet/StandinGen`, `task standin` → `out/standin/26139947/` (never tracked) | clean: 13,358 types, Assembly-CSharp 100% types / 99.9% methods; net9 ref pack; non-`UnityEngine.Object` fields = auto-properties, entity fields throw `Rsf.Standin.NotImpl` |
| impl partials | `dotnet/Standin/Impl/` (NotImpl/Chain, Bridge, StringView, ConsoleSystem Option/Arg/Command/Index, BasePlayer.IPlayer) | compiled into the stand-in; not yet exercised at runtime |
| Oxide from source | `dotnet/oxide/` (`fetch.sh` pins Oxide.Common a9da442, Core e29afa6, CSharp 8c599ee, Rust 5a033c3 = release 2.0.7900; `patches/*.patch`) | all four build for net9 against the stand-in. Not vendored (MIT, but third-party and per-pin). Patches: Cecil 0.11 `VariableDefinition`, `RSF_OXIDE_DIR` instance dir, Analytics/Sentry off, `BaseMountedWeapon` drift. Oxide.References replaced by NuGet Newtonsoft 13.0.1 / protobuf-net 3.2.45 / Cecil 0.11.6 / Mono.Posix.NETStandard / WebSocketSharp-netstandard, `Aliases="References"` |
| in-process compiler | `dotnet/oxide/Oxide.CSharp/{CompilerService,RoslynCompiler}.cs` replace upstream `CompilerService.cs` | builds; per-file error isolation (drop failing plugin, recompile rest); untested at runtime |
| host driver | `dotnet/RsfHost` (`Entry`, `Native`, `Driver`, `HookSync`, `Commands` stub); `task plugins:build` → `out/plugins/26139947/` | builds |

## The blocker

`cargo test -p rsf-plugins --test host -- --ignored` (empty plugins dir, real Oxide boot) dies with SIGSEGV,
no managed output. The stub driver (no Oxide) passed the same test, so the crash is in `Driver.Boot` →
`Interface.Initialize()`. Suspects, in order:
1. A managed exception escaping on a non-sim thread (Oxide's compile/ThreadPool work, `FSWatcher`), or
   `Host.Log` called from a ThreadPool thread while Rust's tracing has no subscriber: first install a
   `tracing_subscriber` in the test and add `AppDomain.CurrentDomain.UnhandledException` logging.
2. `Mono.Posix.NETStandard` native `libMonoPosixHelper` (FSWatcher symlink scan on Unix).
3. Rust's SIGSEGV stack-overflow handler vs CoreCLR's NullReference signal handling on the test thread.
Repro: `task plugins:build`, then the ignored test with `--nocapture`; run under `gdb -batch -ex r -ex bt`
or set `DOTNET_DbgEnableMiniDump=1`.

## Next (phase 1 remainder)

1. Fix the boot crash; un-ignore the test (it skips cleanly without .NET or `out/plugins`).
2. `Commands.cs`: console = `new ConsoleSystem.Arg(option, line)` → `Interface.CallHook("IOnServerCommand", arg)`
   (stop on bool) → `Index.Server.Find` → `cmd.Call(arg)` → `Host.Reply(arg.Reply)`; chat =
   `IOnPlayerChat(userId, name, text, channel, BasePlayer)` with a cached `BasePlayer` proxy (impl:
   `userID`, `displayName`, `UserIDString`, `IsConnected`, `IsAdmin`, `ChatMessage` → `Bridge.Chat`,
   `activePlayerList` over an implemented `ListHashSet<T>`), `UnityEngine.Object` ==/!=/bool as reference
   checks. Set `Rsf.Standin.Bridge.*` from `Driver.Boot` to `Host.*`.
3. Run Oxide's boot path and implement what `NotImpl.Hits` lists (recon § 5: `World.SaveFileName`,
   `ConVar.Server.ip/port/hostname`, `BuildInfo`, `CommandLine.GetSwitches`, `Pool`).
4. modscan `--standin` mode: compile each `out/modscan/src/oxide/*.cs` against `out/plugins/26139947` and
   report errors + `NotImpl.Hits` per plugin after Init/Loaded/OnServerInitialized; count the top-50 that load.
5. Server test: `Harness::with(|c| c.plugins.dir = Some(..))`, two real plugins from `out/modscan/src/oxide`
   (pick small ones from the greedy order: NoGiveNotices, Welcomer), a console command, a timer via
   `h.advance`. Only one test per binary may boot CoreCLR.
6. `docs/server/PLUGINS.md` (write once at the end), CLAUDE.md layout line.

Phase 2 after that: core proxies (research/12-mod-compat.md § Recommended order 3–4), first hook sites
gated by `rsf_plugins::subscribed(Hook::X)`.
