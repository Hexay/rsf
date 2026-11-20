# Plugin load check and runtime soak

Both run the `plugin-load` binary (`crates/rsf-plugins/src/bin/plugin-load`) against a built host
(`task plugins:build`; a branch host with `PLUGINHOST=out/x/host`).

## Load check (`task modscan:load`, background, ~1 min for the top 50, ~9 min for the top 500)

Each plugin loads in its own process, with OnServerInitialized, a player joining, waking
(OnPlayerSleepEnded) and chatting, and 30 frames. Its world (`plugin-load/world.rs`) holds only a
fresh server's important entities (EnvSync, net_global, tree_manager) and the joined players
(spawned, net ids from 10, all in network group 1 and subscribed to it); terrain, physics and
navmesh reads come back empty. Output: `out/modscan/load.md` + `load.json`, status per plugin
(ok | degraded | compile | failed | crash), ranked blocking stand-in members, compile errors.
`load.json`'s `stacks` and load.md's "Degraded and failed: logged stacks" hold every logged error
with the stack Oxide wrote after it (plugin frames; Oxide/BCL/RsfHost frames dropped unless that is
all there is; `(no stack)`: none logged).
- `-- -j N` children at once (default 6, ~0.4 GB RSS each; top 500 on the shared box: 55 min
  serial before the reference cache, 8.6 min at 6). One plugin per process stays: plugins sharing
  an Oxide process share hooks, static state and the process-wide stand-in hit/error report, so
  a neighbour could change a verdict. `DOTNET_TieredPGO=0` was measured and gave nothing once the
  framework shaping was cached. A plugin's listed compile errors can vary between runs (Roslyn
  reports them in a concurrency-dependent order, five per file are kept; RaidableBases); the
  status does not.
- `-- --only <Name>` runs one plugin. Wider sets: `TOP=200 tools/modscan/fetch.sh` (resumable, into
  `out/modscan/src/oxide-top200`), then `task modscan:load PLUGINS=out/modscan/src/oxide-top200`.
- `// Requires:` dependencies are copied in transitively (a leading BOM is skipped), from the
  plugin's directory, else from `RSF_PLUGIN_DEPS` (`:`-separated, e.g. `out/modscan/src/oxide-top500`).
- `--one` also stages the plugin's own `[PluginReference]` partners from `RSF_PLUGIN_DEPS`, plus
  their `// Requires:`, not partners' partners (`plugin-load/deps.rs`); the soak stages only
  `// Requires:`. A staged partner's compile error counts against the partner (`rank.rs`).
- The world serves `SpawnHandler.AllSpawnPopulations` from truth `spawns.json` in the server's
  shape (`rsf_plugins::spawns`), counts 0 (no map; vanilla fills them before OnServerInitialized).
- Loading one plugin at a time still fails plugins whose dependency is outside the corpus
  (Economics); a first-run "configuration file is corrupt" notice counts as degraded.
- Compile failures are members vanilla 26139947 lacks: the plugin targets another build (`SetFlag`
  on entities, `Pool.FreeList`, `NPCTalking.ConversationHost`, `ConsoleSystem.Arg.Args` as
  `string[]` (it is `StringView[]`), id structs as uint…). They are not stand-in gaps. Latest
  counts and the per-plugin causes: `research/plugins-handover.md`.
- `RSF_PLUGIN_TRUTH=<dir>` points the load check and the soak's server (`+rsf.truth`) at another
  truth dir, e.g. one holding a staged dump beside symlinks to the shared files.

## Runtime soak (`task plugins:soak`, background, ~5 min; `-- --once` ~2 min)

`plugin-load soak` (`plugin-load/soak/`) stages every plugin a load check marked `ok` (`LOAD=`
its load.json) plus their `// Requires:`, boots the sim `rsf-server` on the bigmap world
(`out/m2-26139947-2000/proceduralmap.2000.2026.289.{map,sav}`, `+rsf.auth dev`, loopback), waits for
every plugin's "Loaded plugin" line, grants each bot `*` (`oxide.grant user`; ids 0–2 and 10–11 are
also `+moderatorid`) and plays:
- 3 `rsf-client bot --scenario auto` bots for the whole run (`--seconds`, default 240);
- 2 scripted bots (`--id-base 10`, `data/plugins/soak.txt`: chat and chat commands, gather,
  craft, loot, lock, deploy/pickup, melee, mount, revive, shoot, a minicopter, death and
  respawn), pass after pass until the run ends.

`--once` (the iteration soak; keep the default for acceptance runs): bots start as soon as the
server logs "plugins: OnServerInitialized called" (no fixed 10 s settle), the scripted bots run one
pass and the auto bots are then interrupted (SIGINT: they print their summary); `--seconds` stays
the cap. 78 plugins, 2026-11-19: 115–164 s vs 273 s; the pass itself varies 45–133 s with the bots'
luck. It found the same 4 error groups as a default run (all at boot or Unload) and 79–89 of the
default's 89 hooks; the ones missed come from the auto bots' random actions (OnOvenToggle,
OnHotAirBalloonToggle, CanPickupEntity…).

The server stops on SIGINT in ~1–13 s (plugins unload; the host's stand-in hit report goes to
`<root>/logs/rsf-report.json`; soak.md's header gives the stop time). Output in `--out` (default `out/plugins-soak`): `soak.md` +
`soak.json`, every failure grouped by (kind, plugin, hook/timer/command, error, first non-framework
frame): `hook`, `timer`, `command`, `error` (Oxide log), `unity` (`[plugins]` lines outside Oxide's
log format: Debug.Log warnings, coroutine exceptions), `host` (rsf-plugins WARN/ERROR), `panic`;
`slow` (Oxide's "took N ms" warnings) is listed but not counted as an error. Server and bot logs
stay in `--out`.

Options: `--once`, `--server`, `--client` (default `target/sim/…`), `--script`, `--seconds`, `--port`
(29520). A host that refuses the server's ABI fails the run at boot ("running without plugins").
`--sim-seconds N` (counting host only, `$RSF_HOOK_COUNTS`): the bots stop once the snapshot's OnTick
reaches N s of sim time; `--seconds` is then the wall cap (`soak/sim_clock.rs`). Lockstep runs at
0.03–0.25 sim s per wall s with the 78 plugins, so it rarely reaches a reference's 240 s.

A plugin that catches and swallows its own exception (BetterLoot's "Error initializing plugin"):
`RSF_PLUGIN_FIRST_CHANCE=1` on the soak or server logs every exception thrown under a plugin frame on
the sim thread, caught or not, with its stack (`RsfHost/FirstChance.cs`). Soak only that plugin
(a dir holding its symlink, `--seconds 20`): the log is large.

Expected plugin-side failures (not ours): outbound HTTP is refused (StackSizeController's
vanilla-defaults download, so its Unload NREs), missing optional plugins (PlayerDLCAPI,
ImageLibrary warnings).
