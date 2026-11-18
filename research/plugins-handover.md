# Oxide plugin host: handover (2026-11-18, fix-plugins37, plugins39 pass)

Branch `fix-plugins37` (from fix-plugins36-pin 49749132), worktree `/srv/agents/work/rf-plugins5`.
**ABI 18, unchanged** (OnPlayerSetInfo added by name). **Stand-in changed**
(`dotnet/Standin/Impl/OxideHooks.cs`: ItemContainer.Insert/Remove fire OnItemAdded/RemovedFromContainer as
the Oxide-patched vanilla does) and **RsfHost changed** (`WorldHooks.cs` OnPlayerSetInfo, `Players.ConnectionOf`,
`TruthObjects.ResolveItems`): the merge needs `task standin plugins:build` from the merged tree before the
plugin test. Branch builds: `out/plugins39/{standin,host,host-counts,bin}`. Checks (`out/plugins39/test.sh`):
plugins server test, gate clippy set, rsf-plugins / rsf-deploy tests, porttags lint. Filtered regress
(clocks3-loot-s30, alloweditems-bait-s10, corpse-gather-s1) pass.

## Done in this pass

- Reference re-measured (`out/oxide-ref/run3`, `run4`): hook-counts patch takes `RSF_HOOK_DEPTH`
  (frames per caller, default 3); run4 = depth 8 for the container, loot and trigger hooks.
- Goal 1 (container hooks): run4 shows ~70% of vanilla's Removed and ~50% of Added are plugins' own
  Insert/Remove (BetterLoot/SimpleLoot clearing and filling in OnLootSpawn / OnServerInitialized,
  AdminUtilities' DoRemoves on disconnect). The stand-in now fires them (`OxideHooks.cs`). Save-loaded
  items fire Added after their entity's OnEntitySpawned at boot (`item_hooks::loaded_items`).
- BetterLoot failed OnServerInitialized on ours (NRE in LootSpawn.EnsureFilterUpdated): items.json's own
  item mods built LootSpawn assets before ItemManager was filled, leaving `itemDef` null. Fixed by
  `TruthObjects.ResolveItems` after LoadItems. It now initializes as on vanilla.
- Goal 2 (NPC radiation enters): vanilla's are the oil rigs' `oil_rig_radiation` triggers (active
  instances, r 125/120, zero dose). `radiation::EntityTriggers` (truth scene's active entity-carried
  triggers) + `entity_zones` add them to the hook contents only. Our rigs get no scientists in a soak
  (12 NPCs in ~60 s of lockstep sim time, none within 200 m of a rig), so still 0: an NPC-spawn item.
- Goal 3 (OnLootSpawn): vanilla loads every plugin before "Spawning World". `plugins::boot` now runs in
  `Sim::new` before populate / spawn groups / NPCs; OnServerInitialized stays on the first step. Boot-time
  spawns now reach OnLootSpawn (lockstep: FreeableLootContainer 192 = ref). `with_view` gives every
  calling thread the large sigaltstack (the host now boots on another thread than the sim's).
- Goal 4: OnTick = `InvokeRepeating(DoTick, 1, 1/server.tickrate)`, caught up per step
  (`world_hooks::tick`); OnPlayerSetInfo per ClientReady client info (`plugins::set_info`).

## Results

Counted soaks (`out/plugins39/<tag>`, compare with `out/plugins39/cmp.sh t7 t8`):

| hook | ref1 | ref4 | plugins38 s3 (lockstep) | t7 real-time | t8 lockstep |
|---|---|---|---|---|---|
| OnItemRemovedFromContainer | 3989 | 4148 | 574 | 1276 | 1349 |
| OnItemAddedToContainer | 8439 | 8572 | 2895 | 4579 | 4866 |
| OnLootSpawn | 1178 | 1161 | 329 | 823 | 804 |
| OnTick | 2545 | 2484 | 960 | 2566 | 1211 |
| OnPlayerSetInfo | 23 | 29 | 0 | 20 | 18 |
| OnEntityEnter | 218 | 147 | 11 | 7 | 15 |

Lockstep runs reach only ~60–120 s of sim time in the 240 s soak (OnTick / 10), so their counts are
depressed against the reference; real-time runs lack scene NPCs. New error in both: one
ItemModFoodSpoiling.FoodSpoilingWorkQueue.RefreshRefrigeration NRE (NextTick) now that BetterLoot fills.

## Next

- Lockstep soak speed: sim time runs ~4× slower than wall, so the lockstep soak under-counts everything
  time-driven. Either soak longer under lockstep or wait for the NPC line's real-time spawns.
- Container hooks rest: loot respawn volume (vanilla 2057 Removed inside SpawnGroup-spawned SpawnLoot);
  NPC loadouts' GiveItem (ref 501 Added from NPCPlayer.EquipLoadout), EndSleeping (464), corpses (118).
  Use `RSF_HOOK_CALLERS` + `RSF_HOOK_DEPTH=8` on ours too (`soak-counts.sh` passes env).
- FoodSpoiling NRE on the stand-in (NextTick callback).
- From before: restored NPCs have no capsule (NPC line); OnMaxStackable rest; OnPlayerKicked 13/0,
  OnServerInformationUpdated 9/0; unfired by subscribers: OnMapMarkerAdded, OnSamSiteTarget,
  OnNpcConversationEnded, OnExcavatorGather, OnTechTreeNodeUnlock(ed), OnEntityReskin(ned).

## Tools

- `out/plugins39/build.sh [host|hostonly]`, `bins.sh`, `test.sh [quick]`, `build-counts.sh`,
  `soak-counts.sh <tag> [host] [bindir]` (env `TRUTH`, `PLUGINS`, `RSF_SOAK_SERVER_ARGS`), `cmp.sh <tags>`.
- Reference: `tools/oxide-ref/build.sh`, `RUN=out/oxide-ref/runN RSF_HOOK_DEPTH=8 RSF_HOOK_CALLERS=a,b soak.sh`.
