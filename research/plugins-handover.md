# Oxide plugin host: handover (2026-11-13, fix-plugins9)

Branch `fix-plugins9`, worktree `/srv/agents/work/rf-plugins5`. 463d0caf (ABI 8: team hooks,
cupboard/turret/explosive hooks, TerrainMeta.Path monuments) is merged (8944ab5c) and the shared
host is rebuilt for ABI 8. The follow-ups on top raise the ABI to **9** (`HostApi.terrain`): after
they merge, the shared `out/plugins/26139947` needs `task plugins:build` again. Branch-local host:
`out/plugins6/host`. How it works: `docs/server/PLUGINS.md`.

## State

- Top-200 load (`out/plugins6/load200`, ABI 9 host): 155/200 load, ok 146, degraded 9
  (fix-plugins8: 155 / ok 140). Compile failures (34) are plugins written for other builds
  (e.g. ImageLibrary's `FileStorage.HasFiles` is not in 26139947), not stand-in gaps.
- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`;
  the kept root's `logs/` has stack traces and `Puts` output (delete it afterwards). A probe
  plugin printing `X == null` for suspect singletons finds a no-inner-frame NRE fastest.

## Done on the follow-up commit

- CanMoveItem also for loot-panel moves (`loot::panel::move_from_loot`: box, sleeper, corpse;
  item passed as `HookItem`, host builds an Item with the server's uid, no parent).
- OnTeamDisband / OnTeamDisbanded (`teams::disband`, needs the last leader's entity).
- The 4 startup NREs: Build = `FileSystem.Backend` null (now a backend whose cache keys are the
  truth prefab paths); CustomVendingSetup = `player.inventory.loot` null (now an empty
  PlayerLoot); Authentication = plugin-load never woke its player (it now fires
  OnPlayerSleepEnded); GrTeleport = `TerrainMeta.HeightMap/WaterMap` null (now served, see below)
  and next blocks on `NavMesh.SamplePosition`.
- `TerrainMeta.HeightMap/WaterMap/TopologyMap.GetHeight/GetTopology` and
  `WaterLevel.GetWaterLevel` read the server's maps (`HostApi.terrain`, `rsf_plugins::Terrain`);
  `TerrainMeta.Size/Position` from `server.worldsize`. HeightMap is used by 21 of the top 200.
- ZoneManagerAutoZones regressed with the monument proxies (null `displayPhrase`): now an empty
  Phrase; `tools/truth` MonumentDump emits `displayToken`/`displayEnglish` for the next truth run.

## Remaining

- Stand-in gaps, one plugin each: `WWWForm` (AdminLogger), `Physics.defaultPhysicsScene`
  (BuildingWorkbench), `NavMesh.SamplePosition` (GrTeleport, would need rsf-nav), EnvSync
  (ClearNight).
- Truth re-extract for monument display phrases; dungeon cells/links, roads, rails on
  TerrainPath; World.SpawnedPrefabs empty; BiomeMap/AlphaMap and normalized-coord overloads.
- Hooks needing a player entity are skipped without one (Promote, Disband).
- Hooks inside a managed call are skipped (CanLootPlayer while CanBeLooted is routed).
- Older items: PersistantPlayerInfo store, inventory write-back beyond GiveItem, open loot panel
  not mirrored into `PlayerLoot`, non-player health setters outside Hurt, `TOD_Time.ProgressTime`
  writes; `vehicle/mount.rs` over 300 lines.
