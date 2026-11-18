# Oxide plugin host: handover (2026-11-18, fix-plugins38, plugins40 pass)

Branch `fix-plugins38` (from fix-plugins37-pin a8e80747), worktree `/srv/agents/work/rf-plugins5`.
**ABI 18, unchanged** (`Terrain` kind `0x40 | mask` = biome reuses the terrain call). **Stand-in changed**
(`Standin/Impl/Terrain.cs` TerrainBiomeMap.GetBiome, `Writes.cs` Item.Initialize runs the container mods'
OnItemCreated) and **RsfHost changed** (`WorldSync.cs` BiomeMap, `ItemHooks.cs` corpse containers,
`Entities.cs` instance name = prefab path, `Driver.cs` SIGINT registration): the merge needs
`task standin plugins:build` from the merged tree before the plugin test. Branch builds:
`out/plugins40/{standin,host,host-counts,bin}`. Checks: `out/plugins40/test.sh`.

## Done in this pass

- FoodSpoiling NRE: `TerrainMeta.BiomeMap` was null (ItemModFoodSpoiling.RefreshRefrigeration's
  `GetBiome(pos, Arctic)`). Now a proxy sampling the server's biome layer. Behind it, in the same
  BetterLoot NextTick callback: ItemModContainer.OnVirginItem moved default contents into a null
  `item.contents` (the stand-in's Initialize ran no mod's OnItemCreated). Both soaks now error-free.
- BetterLoot `OnLootSpawn(LootFill)` ArgumentNullException (lockstep only): `LootFill.name` was null.
  Entity proxies are now named by prefab path, as GameManager.CreatePrefab does.
- Corpses: LootableCorpse.SetUpContainerFromSource fires Removed (player container) + Added (corpse
  container) per item (`combat/corpse.rs` notes, `item_hooks::container_owner` resolves PlayerCorpse).
  Real-time: 137 corpse Added (ref 118 from SetUpContainerFromSource).
- Shutdown: the CLR's SIGINT default killed the server before its Ctrl+C shutdown, so OnServerShutdown /
  plugin Unload never ran. Now OnServerShutdown 1, OnPluginUnloaded 77 (ref 77). StackSizeController's
  Unload NRE that follows is vanilla's too (ref oxide log).
- Lockstep fairness: `plugin-load soak --sim-seconds N` (SIM=N in soak-counts.sh) stops the bots at N s
  of sim time read from the counts snapshot. Measured lockstep speed: 0.25 (t8), 0.12 (l1), 0.035 (l2)
  sim s per wall s, so 240 s would take 15 min to 2 h. Decision: compare **real-time soaks** (sim = wall)
  against the references; lockstep runs are for NPC-driven hooks only, read per owner category.
- `RUST_LOG=…,rsf_server::plugins::moves=debug` logs each server-fired container hook's owner
  (short prefab, container index; -9 = unresolved).

## Results

`cmp.sh t7 r1` (real-time 240 s; r1 = this branch):

| hook | ref1 | ref4 | t7 | r1 |
|---|---|---|---|---|
| OnItemRemovedFromContainer | 3989 | 4148 | 1276 | 3476 |
| OnItemAddedToContainer | 8439 | 8572 | 4579 | 6849 |
| OnLootSpawn | 1178 | 1161 | 823 | 807 |
| OnServerShutdown / OnPluginUnloaded | 1/77 | 1/77 | 0/0 | 1/77 (s1) |

Container gap left is spawn volume, not routing: LootContainer spawned 1078 (ref4) vs 737 (r1) / 766
(l2 lockstep); NPCDwelling 82 vs 9 real-time / 85 lockstep (scene spawn groups, npc44). NPC loadouts
route (l2: 382 NPC Added in 84 s sim). EndSleeping's 464 = AdminUtilities' restore in
OnPlayerSleepEnded (plugin frames are hidden in the ref callers); ours fires through the stand-in,
the count follows wakes (OnPlayerSleepEnded 41 ref vs 15 r1).

## Next

- Loot spawn volume: ref's 726 OnLootSpawn come from SpawnGroup.SpawnInitial at boot; ours spawns ~330
  fewer LootContainers. Split ours by prefab against a ref scene dump.
- Real-time re-soak after npc44 (scene NPCs in real time).
- Lockstep is 4–30× slower than wall with plugins; worth a profile (host frame per 1/32 s step?).
- Under-firing by subscribers (`gaps.sh r1`): OnPlayerSleep(Ended) 46/19, 41/15 (bot wake count);
  OnEntityEnter 147/3; OnDispenserGather 20/0 (routed and tested; the soak's bots never gather on ours);
  CanCraft 20/9; OnLootEntityEnd 16/7; CanCombineDroppedItem 384/0 real-time; OnItemDropped 250/4.
- BlueprintShare OnItemAction NRE on a mutation bot's "study" of a non-blueprint (vanilla would throw
  the same; ref bots never study).
- From before: restored NPCs have no capsule; OnMaxStackable rest; OnPlayerKicked 13/0,
  OnServerInformationUpdated 9/0.

## Tools

- `out/plugins40/build.sh [host|hostonly]`, `bins.sh`, `test.sh [quick]`, `build-counts.sh`,
  `soak-counts.sh <tag> [host] [bindir]` (env `TRUTH`, `PLUGINS`, `SECS`, `SIM`, `RSF_SOAK_SERVER_ARGS`),
  `cmp.sh <tags>` (raw counts + sim s row; `EXTRA=` more hooks), `gaps.sh <tag> [n]`.
- Reference: `tools/oxide-ref/build.sh`, `RUN=out/oxide-ref/runN RSF_HOOK_DEPTH=8 RSF_HOOK_CALLERS=a,b soak.sh`.
