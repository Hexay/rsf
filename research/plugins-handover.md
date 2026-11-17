# Oxide plugin host: handover (2026-11-14, fix-plugins18)

Branch `fix-plugins18` (origin/fix-plugins17 + origin/master 83baf029 + work below), worktree
`/srv/agents/work/rf-plugins5`.
ABI **13** (unchanged). Stand-in changed (`Standin/Impl`: Routed.cs, Logging.cs) and RsfHost and
Oxide.CSharp changed: the shared `out/plugins/26139947` needs `task plugins:build` after the merge.
Branch host: `out/plugins18/host2` (stand-in `out/plugins18/standin2`); tests: `out/plugins18/t2.sh`;
gate with `RSF_PLUGIN_HOST=…/out/plugins18/host2 tools/fixgate.sh`.
Truth: nothing new.

## Done on fix-plugins18

- Gate routes run their body inside the patched call (`plugins::route_gate::gate`, closure on a
  thread-local stack): Harmony order prefix → body → postfix, postfixes see `__result`, the args
  the prefixes left and the world after the body. Hooks inside a routed body fire (the host is
  lent: `PluginHost::lent`). Every gate site converted (effects, ownership, chat, PlayerInit,
  save, both dispenser gates). Tests: `tests/plugins/routes.rs` (`rsf.order`),
  `tests/plugins/harmony.rs` (`rsf.gorder`).
- HarmonyMods: vanilla's HarmonyLoader port was already in; added `harmony.load/unload`
  (`RsfHost/Commands.cs` HostOwned). Modscan Harmony rerun (`out/plugins18/modscan`): top unrouted
  target ServerMgr.OpenConnection is now routed (Query, replayed at boot after Load).
  Bootstrap.StartupShared skipped (mods load inside it).
- OnItemUse at container sites: turret ammo, quarry, coop, vehicle fuel, turret aim, torpedo,
  fuse, fertilizer, throw, craft (`item_hooks::item_use_in` / `item_use_loose`). Not: upkeep pay.
- ConstructableEntity DoRepair (`combat::repair_construct`, `Construction` component, addedResources
  save). Not modelled: PlayerDetectionTrigger, timePlaced. Test `tests/construct.rs`.
- Top-500 fixes: player proxy ItemCrafter + PlayerEyes, blueprint index incl. non-craftable
  (`TruthData.IndexBlueprints`), null GameObjectRef → empty, Application.logMessageReceived and
  stack-trace types, ColorTranslator CS0433 (`RoslynCompiler.HideMoved`), probe runs a frame
  before chat (Start).

## Top-500 (`out/plugins18/load500b`: 386/498 load, 357 ok, compile 100, degraded 29, failed 12)

Before the fixes: 383 load / 348 ok. Compile failures are members 26139947 lacks (SetFlag,
ClientRPCPlayer, ItemId vs uint, Pool.FreeList, FileStorage overloads…). Degraded/failed are
plugin-side (missing dependency plugins, Discord ext, new configs, outbound HTTP refused) except:
- EntityReducer: needs `SpawnHandler.Instance.AllSpawnPopulations` (spawn populations not mirrored).
- BuildingSkins, StatisticsDB: OnPlayerConnected NRE on absent dependency plugins.

## Not done / next

- SpawnHandler mirror (EntityReducer and spawn-tuning plugins).
- Upkeep-pay OnItemUse (items taken whole); TrainCar ActualDeath re-invoke.
- Routes for BaseCombatEntity.Die, BasePlayer.OnDisconnected, ShouldDropActiveItem (2 mods each).
- PlayerEyes view angles and the craft queue are not mirrored.
- Older notes: `git show 056e6b8f:research/plugins-handover.md`, `git show a154f436:…`.

## Tools

- One plugin: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 RSF_PLUGIN_LOAD_KEEP=1
  target/debug/plugin-load --one <file.cs> --host <dir>` (Oxide's log: `/tmp/rsf-plugin-load-<pid>/logs`).
- Top 500: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load --host
  out/plugins18/host2 --plugins out/modscan/src/oxide-top500 --out out/plugins18/load500b` (~25 min).
- Branch host rebuild: `task plugins:build STANDIN=out/plugins18/standin2 PLUGINHOST=out/plugins18/host2`;
  never rebuild a host a running load check uses.
- A hook's vanilla point: Rust.opj (`out/oxide-src/Oxide.Rust/resources/Rust.opj`) and
  `task rsre -- show 26139947 "Type::Method" --il`.
- botfarm repro in a worktree needs `target/sim/libsteam_api.so` (from `steamworks-sys-*/out`).
