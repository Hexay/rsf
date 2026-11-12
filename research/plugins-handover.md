# Oxide plugin host: handover (2026-11-12, fix-plugins3)

Branch `fix-plugins3`, worktree `/srv/agents/work/rf-plugins3` (own outputs in `out/plugins3/`:
`standin/`, `host/`, `load/`). How it works: `docs/server/PLUGINS.md`. Oxide recon:
`research/plugins-oxide-recon.md`.

## State

- Top 50 (`task modscan:load`, `out/plugins3/load/load.md`): **39/50 load (ok 26, degraded 13)**;
  compile 10, failed 0, crash 1. Trajectory this branch: 34 (start) → 37 (vanilla bodies,
  real fields/initializers) → 39 (proxies, facades, `// Requires:` deps in the harness).
- Stand-in: decompiled vanilla bodies for data types and pure Unity members (~33k bodies, ~900 fall
  back to throwing). Generation ~3 min, peak RSS ~2.5 GB.
- Proxies: Unity component model, entity proxies over `WorldView`, prefab templates and item mods from
  truth, SingletonComponent instances, TOD_Sky sky clock both ways, GameManifest.Current.
- Phase 2 hooks (ABI 3): OnEntitySpawned, OnEntityKill (cancel), OnEntityTakeDamage (cancel + scaled
  damage back), OnEntityDeath, OnPlayerSleep, OnPlayerSleepEnded, OnPlayerRespawned — sites and
  gaps in PLUGINS.md § Entity hooks; tested in `rsf-server` `tests::plugins`.

## Remaining blockers

- ChestStackMultiplier times out (was degraded): likely a vanilla body or prefab template loop in
  OnServerInitialized — run `RSF_PLUGIN_LOAD_KEEP=1 plugin-load --one … --host out/plugins3/host`
  and read `logs/`.
- NREs in OnServerInitialized: AdminRadar, RemoverTool, AutoDoors, BlueprintManager,
  DangerousTreasures; Godmode cannot fetch the player prefab's PlayerMetabolism (template
  components are only the entity itself, no child components).
- Stand-in hits: `UnityEngine.Time.time`/`realtimeSinceStartup`, `Color..ctor`, `Vector4.zero`,
  `Assert.IsTrue`, `BasePlayer.allPlayerList` — engine members needing impls (or extend Purity to
  the engine's managed bodies).
- API drift vs 26139947 (not stand-in gaps): `SetFlag`, `Pool.FreeList`, `ConversationHost`,
  `NetworkableId`/`FileStorage` signatures, `SamSite.serverTargets`, `FileStorage.GetCrc`,
  `string.IsNullOrEmpty()` extension; SignArtist CS0507 (an override's access); XPerience needs
  Oxide.MySql (out/oxide-src has it; not built).
- Proxies are read-mostly: plugin writes (Transform.position, flags, health, PersistantPlayerInfo,
  item moves) do not reach the ECS yet; TOD sunrise/sunset are fixed 7/19.

## Next

1. Fix the ChestStackMultiplier hang and the OnServerInitialized NREs (stack traces via the KEEP env).
2. Engine impls for Time/Color/Vector4/Assert; `BasePlayer.allPlayerList`.
3. Write-back: entity field/property sets → server (position, flags, health, skin), items.
4. More hook sites (loot family, gather, DoBuild, CanXxx) at vanilla call points, gated the same way.
