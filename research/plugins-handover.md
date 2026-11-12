# Oxide plugin host: handover (2026-11-12, fix-plugins4)

Branch `fix-plugins4`, worktree `/srv/agents/work/rf-plugins4` (own outputs in `out/plugins4/`:
`standin/`, `host/`, `load/`, `probe/`). How it works: `docs/server/PLUGINS.md`. Oxide recon:
`research/plugins-oxide-recon.md`.

## State

- Top 50 (`task modscan:load PLUGINHOST=out/plugins4/host LOADOUT=out/plugins4/load`): LOADCOUNT.
  Trajectory: 34 → 39 (fix-plugins3) → LOADCOUNT_SHORT (this branch).
- ABI 4 (`EntityWrite`, `ItemGive`, `SkyTime.sunrise/sunset`). The shared `out/plugins/26139947`
  is still ABI 2 until fix-plugins3/4 reach master and someone runs `task plugins:build`; tests
  skip on an ABI mismatch.
- Diagnosis: Oxide's CSPlugin rethrow keeps the plugin's stack (`ExceptionDispatchInfo`, in
  `dotnet/oxide/patches/Oxide.Core.patch`), so load.md problems show the failing plugin frame.
  For one plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`.
- Server plugin test by hand needs libsteam_api.so on the loader path (PLUGINS.md § Tests).

## Done this branch

- Fixed: ChestStackMultiplier (GameManifest.Load no-op; its "timeout" did not reproduce alone,
  ~8 s), RemoverTool/AutoDoors/DangerousTreasures/Godmode (player parts on the prefab template),
  BlueprintManager (bpList from truth), AdminRadar (`ServerInstance` singletons).
- Engine: CoreModule value types/static classes run vanilla (Color, Vector4, Quaternion, Assert…);
  Time from the server clock; iterator getters pure (allPlayerList); timed coroutine yields.
- Write-back: position/flags/health diff, GiveItem; TOD sunrise/sunset ported.
- Hooks: OnEntitySpawned for pre-boot entities; CanLootEntity, OnLootEntity, OnLootEntityEnd,
  OnCollectiblePickup.

## Remaining blockers

REMAINING

## Next

1. OnDispenserGather / OnDispenserBonus (GatherManager, #1): Rust.opj puts it in
   `ResourceDispenser.GiveResourceFromItem` after the item is created (`this, player, item`), and
   plugins change `item.amount` — needs an item in/out ABI (item id + amount pointer) and a
   ResourceDispenser proxy on the entity; our site is `gather/dispenser.rs` (`give_from_item`'s
   caller, before `give_item`).
2. CanBuild / OnEntityBuilt (`building/planner.rs` DoBuild(CreateBuilding), `building/build.rs`).
3. Mirror the server's inventory (containers, items) and metabolism into player proxies; item
   moves/removals back to the server. PersistantPlayerInfo (blueprints) still proxy-only.
4. API drift (compile failures) is not ours to fix; see PLUGINS.md § Tests.
