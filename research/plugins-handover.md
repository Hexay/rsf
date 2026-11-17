# Oxide plugin host: handover (2026-11-17, fix-plugins20)

Branch `fix-plugins20` (from fix-plugins19 9a1faa0c; origin/master not merged in yet: fix-plugins19 was
still queued), worktree `/srv/agents/work/rf-plugins5`.
ABI **15** (14 → 15: `EntityInfo.eyes`, `HookAbi.items`/`items_len`, HostApi `magazine`, `convar`,
`craft_queue`; write kind `WRITE_MAGAZINE`; sites `BaseCombatEntity.Die(HitInfo)`,
`BasePlayer.OnDisconnected()`, `BasePlayer.ShouldDropActiveItem()`). The shared host needs
`task plugins:build` at the merge. Branch host: `out/plugins20/host` (stand-in `out/plugins20/standin`);
gate with `RSF_PLUGIN_HOST=…/out/plugins20/host tools/fixgate.sh`. Truth: nothing new.

## Done on fix-plugins20 (code complete; soak not yet re-run on it)

- AdminUtilities OnPlayerDisconnected NRE: cause confirmed by reading the plugin and the host, not by
  a run: `AdminUtilitiesItem..ctor` reads `((BaseProjectile)item.GetHeldEntity()).primaryMagazine.contents`;
  `GetHeldEntity` resolves the held entity's proxy (`ItemInfo.held`), and entity proxies were bare
  `Proxy.Create` objects, so `primaryMagazine` was null. Fix: every new entity proxy gets its prefab's
  truth fields (`Prefabs.Fill` in `Entities.Of`: magazine definition, `_maxHealth`, collectible
  `itemList`…), and a gun proxy's magazine (capacity, contents, ammo type) is the server's
  (`HostApi.magazine`, `Entities.Refresh`); a plugin's `contents` write goes back (`WRITE_MAGAZINE` →
  `guns::magazine::set_ammo_count`). Cost of `Prefabs.Fill` per proxy is unmeasured: watch boot and
  first enumeration time in the next soak.
- GatherManager OnCollectiblePickup: the hook now gets `itemList` built from the server's list
  (`HookAbi.items`), and amounts plugins leave are what DoPickup gives (`loot::pickup`).
- EntityReducer's convar path: truth convars.json variables are in `ConsoleSystem.Index.Server`
  (`RsfHost/ServerConvars.cs`); `String`/`Set` read and set the server's value at once
  (`conn::convars::get_or_set`, which `run` now uses). Population convars apply live
  (`populate::plugin::set_population_convar`, port of ConvarControlledSpawnPopulation.TargetDensity).
  Console lines naming a convar stay the server's (`Commands.Console`); Oxide now refuses a plugin
  command named like a convar, as vanilla. Test: `tests/plugins/proxies.rs convar`.
- Routes: `BaseCombatEntity.Die` (gate in `combat::hurt::die` and the player's `wounded::base_die`;
  plugin's own Die on any combat entity → `hurt_call::die_call`; Routing calls it non-virtually),
  `BasePlayer.OnDisconnected` (gate around OnPlayerDisconnected + teardown in `conn::on_disconnected`),
  `ShouldDropActiveItem` (query in `wounded::die`).
- Mirrors: `PlayerEyes.bodyRotation` (server `body_rotation`), the craft queue (read-only,
  `PlayerSync.RefreshCrafting`).
- `rsf-plugins/src/args.rs` split out of lib.rs (size).

## Not verified / next

- Re-run `plugins:soak` on the 39 (`--plugins out/modscan/src/oxide --load out/plugins19/load500/load.json`)
  and the widened set (below) with `out/plugins20/host` and a rebuilt `target/sim/rsf-server`; confirm
  the AdminUtilities and GatherManager groups are gone. No route/mirror has a test beyond `convar`.
- Widened soak set staged: `out/plugins20/top100` (symlinks, ranks 1–100 from `out/modscan/page*.json`;
  78 ok in load500: the 39 + 39 more). Baseline run (fix-plugins19 server + host, binaries saved in
  `out/plugins20/base/`) was started into `out/plugins20/soak100-before` — check it finished.
- Top-500 load check rerun at the end (`out/plugins20/load500`), compare with `out/plugins19/load500`.
- TrainCar ActualDeath: not a plugin gap — TrainCar.OnDied's corpse invoke, ActualDeath and DoRepair's
  CancelInvoke are unported (vehicles area; `combat::repair_own::train_car_revive`).
- Older notes: `git show 9a1faa0c:research/plugins-handover.md` (fix-plugins19), `48dbdb6d`.

## Tools

- Soak: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load soak --host
  out/plugins20/host --plugins <dir> --load out/plugins19/load500/load.json --out out/plugins20/soak-N`
  (~8 min; `--server`/`--client` for other binaries; the server needs `libsteam_api.so` next to it).
- One plugin: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 RSF_PLUGIN_LOAD_KEEP=1
  target/debug/plugin-load --one <file.cs> --host <dir>`.
- Top 500: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load --host
  out/plugins20/host --plugins out/modscan/src/oxide-top500 --out out/plugins20/load500` (~25 min).
- Branch host rebuild: `task plugins:build STANDIN=out/plugins20/standin PLUGINHOST=out/plugins20/host`.
- A hook's vanilla point: Rust.opj and `task rsre -- show 26139947 "Type::Method"`.
