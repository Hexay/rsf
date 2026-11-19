# Oxide plugin host: handover (2026-11-19, fix-plugins38, plugins41 pass)

Branch `fix-plugins38`, worktree `/srv/agents/work/rf-plugins5`; master d866cd88 merged in (2f27f0aa).
**ABI 18, unchanged. Stand-in unchanged since plugins40. RsfHost changed** (`PlayerHooks.cs` CanCraft
flag 2 + LootFill.StorageContainer, `Entities.cs` NPC userID): the merge needs `task standin plugins:build`
from the merged tree before the plugin test. Branch builds: `out/plugins41/{standin,host,host-counts,bin}`.
Checks: `out/plugins41/test.sh` (rsf-server compiles go through `tools/locked.sh build`).

## Done in this pass

- Merge of master (npc43/44: kept both `npc_target` and `place` in `animal/brain/mod.rs`).
- CanCraft(PlayerBlueprints, ItemDefinition, skin) at PlayerBlueprints.CanCraft (`craft::console`).
- GenerateScrap: scrap that does not fit is dropped at the container (`loot::drop_overflow`), was removed.
- OnPlayerSleep for every loaded player/NPC (BasePlayer.Load fromDisk → StartSleeping, after its
  OnEntitySpawned + items); OnPlayerSleepEnded at NPCShopKeeper.DelayedSleepEnd.
- AdminPanel OnPlayerSleepEnded NRE: NPC proxies had no UserIDString (now their net id; vanilla's
  is random, not on the ABI). BetterLoot OnLootSpawn(LootFill) NRE: `StorageContainer` was unset.
- Reference callers run `out/oxide-ref/run5` (`RSF_HOOK_CALLERS` for the gap hooks) and `run6` (tap
  probes `out/plugins41/probes-scrap.toml` on GenerateScrap / Item.Drop).

## Results

`cmp.sh r1 r3` (real-time 240 s; r3 = this branch). Soak errors: only StackSizeController's Unload NRE
(vanilla's too).

| hook | ref1 | ref4 | r1 | r3 |
|---|---|---|---|---|
| OnItemRemovedFromContainer / Added | 3989/8439 | 4148/8572 | 3476/6849 | 4259/8555 |
| OnLootSpawn | 1178 | 1161 | 807 | 1135 |
| OnEntitySpawned | 13954 | 14015 | 11404 | 13181 |
| OnPlayerSleep / Ended | 40/35 | 46/41 | 19/15 | 33/28 |
| CanCraft | 18 | 20 | 9 | 20 |
| OnEntityEnter | 218 | 147 | 3 | 25 |
| OnItemDropped / CanCombineDroppedItem | 264/407 | 250/384 | 4/0 | 10/0 |

Spawn volume is closed by npc44's real-time scene spawn groups (LootContainer 1061 vs ref 1050,
NPCDwelling, scientists, dwellers all within a few).

## Next

- OnItemDropped / CanCombineDroppedItem (run6 probes, measured): 146 of ~250 drops are scrap from
  `SimpleLoot.OnLootSpawn` → `LootContainer.PopulateLoot` → `GenerateScrap` on containers whose
  `inventory.capacity` is 2–3 with 1–3 items (BetterLoot sets `capacity = itemList.Count`). The drops
  then collide (CanCombineDroppedItem ~4.7 per drop). Ours routes the plugin's PopulateLoot
  (`loot::fill::populate_loot`, drops now) but still drops ~0: check whether a plugin's
  `container.capacity` write reaches the server's ItemContainer and the order of BetterLoot/SimpleLoot
  calls inside OnLootSpawn at ServerInit (`player_hooks::loot_spawn_init`). The rest are AdminUtilities
  `inventory.giveid` into full inventories (ChestStackMultiplier re-drops).
- OnEntityEnter (run5 detail): TargetTrigger × NPC vendors 54 needs live NPCAutoTurret targeting
  (`clocks/sentry` runs on replays only; turret line, not plugins). TriggerRadiation × ScientistNPC
  37–47: ours' scientists spawn (25 vs 21) but `zone_hooks` (RUST_LOG `rsf_server::plugins::zone_hooks=debug`)
  sees only 2–3 entities ever inside the 39 zones; compare scientist spawn positions (RSF_WATCH) with
  vanilla's. Not ported: TriggerNoRespawnZone (10–14), horses' TriggerHurtNotChild/PlayerForce (7+7).
- OnPlayerSleep rest: OnPlayerKicked 15/0 — run5 shows 15 StartSleeping from BasePlayer.Kick (a plugin
  kicks bots on vanilla); find which plugin and why it does not on ours.
- From before: lockstep with plugins 4–30× slower than wall; BlueprintShare study NRE (vanilla's too);
  restored NPCs have no capsule; OnMaxStackable rest; OnServerInformationUpdated 9/0.

## Tools

- `out/plugins41/build.sh [host|hostonly]`, `bins.sh` (locked), `test.sh [quick]` (locked),
  `build-counts.sh` (rebuild after any RsfHost change: the soak's default host is host-counts),
  `soak-counts.sh <tag> [host] [bindir]` (env `TRUTH`, `PLUGINS`, `SECS`, `SIM`, `RSF_SOAK_SERVER_ARGS`),
  `cmp.sh <tags>` (`EXTRA=` more hooks), `gaps.sh <tag> [n]`, `rt-boot.sh` (ours on 2000/2026, spawn log).
- Reference: `RUN=out/oxide-ref/runN RSF_HOOK_DEPTH=6 RSF_HOOK_CALLERS=a,b RSF_PROBES=<toml>
  tools/locked.sh vanilla tools/oxide-ref/soak.sh`; callers land in `hook-counts.tsv.detail` (`hook@…`,
  plugin frames hidden), probes in `runN/tap/probe.jsonl` (plugin frames shown in `stack`).
