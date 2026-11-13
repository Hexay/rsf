# Oxide plugin host: handover (2026-11-12, fix-plugins4)

Branch `fix-plugins4`, worktree `/srv/agents/work/rf-plugins4` (own outputs in `out/plugins4/`:
`standin/`, `host/`, `load/`, `probe/`). How it works: `docs/server/PLUGINS.md`. Oxide recon:
`research/plugins-oxide-recon.md`.

## State

- Top 50 (`task modscan:load PLUGINHOST=out/plugins4/host LOADOUT=out/plugins4/load`): **40/50 load
  (ok 35, degraded 5)**; compile 10, failed 0, crash 0. Trajectory: 34 → 39 (26 ok, fix-plugins3)
  → 40 (35 ok) here; the 10 compile failures are API drift, so every plugin that compiles loads.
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
  Time from the server clock; iterator getters pure (allPlayerList); timed coroutine yields;
  `Assert.IsTrue/IsFalse` are `[Conditional]` no-ops as vanilla; `Debug.Assert` logs;
  `Item.Initialize` without Net.sv (plugin-created items).
- Write-back: position/flags/health diff, GiveItem; TOD sunrise/sunset ported.
- Hooks: OnEntitySpawned for pre-boot entities; CanLootEntity, OnLootEntity, OnLootEntityEnd,
  OnCollectiblePickup.

## Remaining blockers

- CUI: InfoPanel, ZLevelsRemastered (and likely Skins) NRE in `CuiHelper.AddUi/DestroyUi` →
  `CommunityEntity.ServerInstance.ClientRPC` (`Net.sv` null). Vanilla spawns a CommunityEntity at
  boot; we do not. Needs: the server's community entity, then ClientRPC("AddUI"/"DestroyUI") from
  the proxy as an effect to that player.
- Harmony (Vanish, HumanNPC): patching stand-in methods throws HarmonyException.
- API drift vs 26139947 (compile, 10): SetFlag, Pool.FreeList, ConversationHost, NetworkableId,
  FileStorage.GetCrc, SamSite.serverTargets, string.IsNullOrEmpty extension, SignArtist CS0507,
  XPerience needs Oxide.MySql.
- Proxies are not mirrored for inventories (empty containers) or metabolism values; item moves
  between proxy containers do not reach the server.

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
