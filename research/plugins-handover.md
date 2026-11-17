# Oxide plugin host: handover (2026-11-17, fix-plugins20, plugins22 pass)

Branch `fix-plugins20` (from fix-plugins19 9a1faa0c; origin/master e591d0ec merged in; fix-plugins19 itself
was still queued for master), worktree `/srv/agents/work/rf-plugins5`.
ABI **15** (14 → 15 in 7547fa34: `EntityInfo.eyes`, `HookAbi.items`/`items_len`, HostApi `magazine`,
`convar`, `craft_queue`; write kind `WRITE_MAGAZINE`; sites `BaseCombatEntity.Die(HitInfo)`,
`BasePlayer.OnDisconnected()`, `BasePlayer.ShouldDropActiveItem()`). 7547fa34 left the managed
`Native.AbiVersion` at 14, so its host refused every boot; fixed in 3f39fcb8. The shared host needs
`task plugins:build` at the merge. Branch host: `out/plugins22/host` (stand-in `out/plugins22/standin`);
gate with `RSF_PLUGIN_HOST=…/out/plugins22/host tools/fixgate.sh`. Truth: nothing new.

## Results (branch binaries + out/plugins22/host)

- 39-plugin soak (`out/plugins20/soak39-11`): 4 errors, 0 ours-side, 0 stand-in hits (soak-6: 25, with
  21 AdminUtilities NREs). Left: StackSizeController Unload (HTTP refused), PlayerDLCAPI/ImageLibrary
  warnings.
- 78-plugin soak (`out/plugins20/top100`): 57 errors / 2 stand-in hits before (`soak100-before`,
  fix-plugins19 binaries) → 6 / 0 (`soak100-after6`). One ours-side group left: "Failed to initialize
  approved skins" (below).
- Top-500 load (`out/plugins20/load500-2`): 386/498 load, 357 ok, no per-plugin status change against
  out/plugins19/load500.
- "slow" lines (~14 s on first connect for every plugin, Unload = run length) look the same before and
  after: a timing artifact, not plugin cost.

## Done in this pass

- Stand-in generator: Burst entry points call their `X$BurstManaged` twin (emitted as `X_0024BurstManaged`;
  GJK.Distance for BuildingWorkbench); purity is optimistic over recursion (`Purity.IsPure`, +1262 vanilla
  bodies, LootSpawn among them); members.tsv has each fallback's compile error in a sixth column.
- Host: crafter sources (main + belt: NoEscape CanCraft), `TOD_Sky.World` from tod.json and Climate's
  Awake presets + weather.json chances (ClearNight), `GameManifest.prefabProperties` from the pooled
  prefab paths (BetterLoot init), asset references resolve to loot.json's LootSpawn trees (BetterLoot's
  vanilla loot path), `TriggerBase.UpdateExcludeLayers` no-op impl (plugin triggers' Awake),
  `GetNetworkPosition/Rotation` from the proxy Transform (EnvSync.Save), `Behaviour.isActiveAndEnabled`.
- `RSF_PLUGIN_FIRST_CHANCE=1` (PLUGINS-SOAK.md): stacks for exceptions plugins swallow.

## Next

- Approved skins: `Skinnable.All` is null (vanilla loads `Skinnable/` assets), so `Rust.Workshop.Approved`
  init throws (Kits/ServerRewards path). Needs a truth dump of Skinnable (Name, ItemName, …) in
  tools/truth, then the host fills `Skinnable.All`.
- Climate `WeatherState` stays at Reset values: mirror the server's (rsf_io::climate models 6 fields;
  Atmosphere/Clouds presets are not in weather.json) through the host API (ABI bump).
- BetterLoot's LootSpawn now runs vanilla on the stand-in (System.Random, ItemManager.Create): check
  items land in server-backed containers via ContainerSync, not just the proxy.
- No route/mirror test beyond `convar` (`tests/plugins/proxies.rs`).
- TrainCar ActualDeath: not a plugin gap (vehicles area; `combat::repair_own::train_car_revive`).
- Older notes: `git show 9a1faa0c:research/plugins-handover.md` (fix-plugins19), `7547fa34` (plugins21).

## Tools

- Soak: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load soak --host
  out/plugins22/host --plugins <dir> --load out/plugins19/load500/load.json --out out/plugins20/soak-N`
  (~8 min; `--port` to run two at once; the server needs `libsteam_api.so` next to it). Sets: the 39 =
  `out/modscan/src/oxide`, the 78 = `out/plugins20/top100`.
- One plugin: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 RSF_PLUGIN_LOAD_KEEP=1
  target/debug/plugin-load --one <file.cs> --host <dir>` (empty world: world-dependent failures need a
  one-plugin soak, PLUGINS-SOAK.md).
- Top 500: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load --host
  out/plugins22/host --plugins out/modscan/src/oxide-top500 --out out/plugins20/load500-N` (~25 min).
- Branch host rebuild: `task plugins:build STANDIN=out/plugins22/standin PLUGINHOST=out/plugins22/host`
  (RsfHost-only change: the `dotnet build dotnet/RsfHost/…` step alone).
- A hook's vanilla point: Rust.opj and `task rsre -- show 26139947 "Type::Method"`.
