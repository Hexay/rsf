# Oxide plugin host: handover (2026-11-17, fix-plugins21, plugins23 pass)

Branch `fix-plugins21` (from fix-plugins20 9aceb9fe, plus f42b6208 = fix-plugins20-pin), worktree
`/srv/agents/work/rf-plugins5`. ABI **16** (15 → 16: HostApi `weather`, `rsf_plugins::WeatherInfo`;
Rust `abi::ABI_VERSION` and managed `Host.AbiVersion` both 16). The shared host needs `task plugins:build`
at the merge (stand-in changed too). Branch host: `out/plugins23/host` (stand-in `out/plugins23/standin`).
Truth to install: `out/truth-stage/plugins23/skinnables.json` → `out/truth/26139947/` (new file, new
`SkinnableDump.cs`; without it the host warns and `Rust.Workshop.Approved` throws as before).
`out/plugins23/truth` = symlinks to the shared truth + that file (`RSF_PLUGIN_TRUTH`).

## Results (branch binaries + out/plugins23/host)

- 78-plugin soak: before 6 errors / 0 stand-in hits (`out/plugins20/soak100-after6`); after
  4 / 0 (`out/plugins23/soak78-3`, staged skinnables): "Failed to initialize approved skins" gone;
  left StackSizeController Unload (HTTP refused), PlayerDLCAPI/ImageLibrary warnings — all plugin-side.
  Without skinnables.json installed the approved-skins pair stays, plus the host's warning.
- Top-500 load (`out/plugins23/load500`): 389/498 load, 360 ok (before 386/357, `out/plugins20/load500-2`).
  GUIShop, XPerience, RustMapApi compile → ok; no other status change.
- Top-500 non-ok causes (141 before; table `out/plugins23/classify.tsv`, columns name, status,
  side, cause, evidence vs the 26139947 decomp):
  - Ours-side, fixed: websocket-sharp `Ext.IsNullOrEmpty` (GUIShop, XPerience; ServerArmour now
    stops at plugin-side id-struct errors), ImageConversionModule not in the stand-in (RustMapApi).
  - Ours-side, harness only: EntityReducer ("SpawnHandler is missing") — the load-check world has no
    populations; the server's mirror serves it. 15 degraded are soft `[PluginReference]` deps the
    one-plugin load check does not copy (MagicPanel family, SpawnModularCar, ZoneManager).
  - Ours-side, not fixable alone: MonumentAddons' `string.Join(ArraySegment)` is ambiguous under .NET 9
    (`params ReadOnlySpan`), but it also uses another build's FileStorage signatures.
  - Plugin-side 131 → 132 (the EventManager group of 4 turned out plugin-side: EventManager itself
    uses `BasePlayer.ClientRPCPlayer`; "Missing dependencies" now keeps the plugin's own errors):
    removed/changed members 97 (SetFlag 17, StringView args 11, id structs 9, authorizedPlayers
    HashSet 7, signatures 7, FileStorage API 5, Pool.GetList/FreeList 5, ClientRPC 5, snapshot 5,
    ItemCraftTask.owner 4, AllItems 3, NPCTalking 2, others 7, EventManager chain 4…), missing deps
    9 + ImageLibrary chain 5, config notices 7, Discord extension 3, refused HTTP 2, filename ≠ class 2,
    API key 1.

## Done in this pass

- Climate mirror (`RsfHost/ClimateSync.cs`): WeatherPresets from weather.json; each frame
  WeatherState (6 fields), blend, seeds, previous/target/next = the server's `weather::state`.
- `Skinnable.All` from truth skinnables.json (`RsfHost/Skinnables.cs`; Rust.Workshop is merged into
  the stand-in, the host dir's Rust.Workshop.dll is an empty facade).
- Tests (`tests/plugins`): weather mirror, skins (null without the file), BetterLoot's vanilla path
  (`lootDefinition.SpawnIntoContainer` in OnLootSpawn → the server's container, real item defs);
  the plugin harness now loads truth convars.json — `proxies::convar` had never passed (the gate
  skipped the test on the shared host's ABI).
- `RSF_PLUGIN_TRUTH` for plugin-load and the soak (PLUGINS-SOAK.md).

## Next

- Atmosphere/Clouds preset fields beyond Fogginess/Coverage are not in weather.json (stay -1).
- Load check: copy `[PluginReference]` plugins found in `RSF_PLUGIN_DEPS` (15 degraded), give the
  Fresh world spawn populations (EntityReducer).
- MonumentAddons-style .NET 9 overload ambiguities: reference Mono-shaped BCL assemblies.
- TrainCar ActualDeath: vehicles area, not plugins. Older notes: `git show 9aceb9fe:research/plugins-handover.md`.

## Tools

- Soak: `RSF_PLUGIN_TRUTH=out/plugins23/truth RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500
  target/debug/plugin-load soak --host out/plugins23/host --plugins out/plugins20/top100 --load
  out/plugins19/load500/load.json --out out/plugins23/soak-N --port 29620` (~8 min).
- One plugin: `RSF_PLUGIN_DEPS=… RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`
  (the kept root's `logs/` holds Oxide's compile log).
- Top 500: `… target/debug/plugin-load --host <host> --plugins out/modscan/src/oxide-top500 --out <dir>` (~25 min).
- Truth dump of one dumper: `SERVER_DIR=… DEST=out/truth-stage/<x> TRUTH_BIN=out/<x>/truth-bin
  RSF_TRUTH_ONLY=skinnables tools/truth-run.sh`.
- Branch host: `task plugins:build STANDIN=out/plugins23/standin PLUGINHOST=out/plugins23/host`.
