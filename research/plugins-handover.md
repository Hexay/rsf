# Oxide plugin host: handover (2026-11-19, fix-plugins43)

## plugins43

Branch `fix-plugins43` from master 419d2871. No `--host` (no RsfHost / stand-in change). Scripts and builds:
`out/plugins43/` (plugins42's, paths moved; `cmp.sh` compares against `REFS`, default run7 run8; `vdecode.py`
decodes probe hex floats; `drops.py` = Item.Drop positions, callers, pairs closer than 1 m).
New reference **run8** (`out/plugins43/ref8.sh`, probes `probes-drop.toml`: scientists, triggers, Item.Drop stack 6,
DroppedItem.OnDroppedOn).

- Scientists in radiation: not spawn placement. Every TriggerRadiation (55) and NoRespawnZone (12) ScientistNPC enter
  is a `scientistnpc_rhib` riding an oil rig boat group toward the rig. The boats spawn on the
  ScientistBoatOilrigManager's 300 m ring at a random angle (FindBoatSpawnPositionInRadius): run7 (-128,1356),
  run8 (366,1115), ours (-5,1110), all ~300 m from (177,1346). Ours' boats never move (VEHICLES.md § Physics
  boundary: no boat body), so no scientist reaches a zone → vehicle/PhysX line. Mounted NPCs sit in world space
  (RepositionPerFrame), so `radiation::contents` is right once boats move.
- Dropped-item combine: equal for the same reason. run7 and run8's single CanCombineDroppedItem is
  ItemPickup×ItemPickup (keycard_red_pickup hit by a blueprint-fragment pickup), as ours' r2. Vanilla's 147 GenerateScrap
  overflow drops (one per container, `transform.position`, zero velocity) never meet another drop (run8: no OnDroppedOn);
  ours' 164 (PopulateLoot) neither (s1 trace: no OnCollision). DropAtRest eggs at one spot don't merge on either side.
- Server_RemoveSavedNumber on a phone without a saved list now kicks (vanilla NRE, run7's only kick: entity.spawn'd
  telephone). Regress on the 6 entries carrying the RPC: all pass.

| hook | run7 | run8 | s1 (this branch) |
|---|---|---|---|
| OnEntityEnter / Leave | 176/85 | 164/40 | 23/1 |
| OnMaxStackable | 5503 | 3350 | 1519 |
| OnEntityKill | 493 | 541 | 615 |
| OnItemDropped / CanCombineDroppedItem | 163/1 | 166/1 | 173/0 |
| OnPlayerSleep / Ended | 32/27 | 34/29 | 36/31 |
| OnServerInformationUpdated | 10 | 10 | 9 |

- The RemoveSavedNumber kick raises `kicked` in bagpose-savedlaunch-s6, combat5-flame-s26, deaths3-prevlives-s3 and
  vehicles3-deepsea: each window's vanilla.log has the same in-window "RPC Error in Server_RemoveSavedNumber" kick, so
  the ratchet moves toward vanilla (Regress-Accept trailers on 3cbc9f44). Vanilla's list only becomes non-null through
  Server_AddSavedNumber/AddSavedNumber (InitSavedNumbers, even for an invalid contact) or a save carrying it.

OnMaxStackable gap, measured (run9 = `ref9.sh`, probe `Item.MaxStackable` stack 3; ours s3 = RSF_HOOK_CALLERS + debug
line `stack_hooks` "at a collision enter"): vanilla 2857, ours 1441. DroppedItem.OnCollision accounts for 1237 vanilla
vs 151 ours. Scrap overflow dropped at the crate's pivot gets ~7.6 PhysX contact enters per drop (terrain and crate),
ours' sphere gets one. BoatAI.EnsureHasFuel → AddFuel accounts for 183 (3 boats every 4 s, refilled as they burn fuel
driving: boats again). The rest (CanStack/MoveToContainer from loot and BetterLoot, GiveItem, ChestStackMultiplier's
own calls on OnItemDropped 162 vs ~164) is within bot variance. So the hook port isn't missing anything here; the gap is
physics contact fidelity (PhysX line: `item_physics/physx` `on_touches` only sees body-body pairs and never calls
`world_item_collided`).

OnEntityEnter gap, measured (run9 callers, all `TriggerBase.OnObjectAdded < OnTriggerEnter`): TargetDetection × vendors
(turret), rhib scientists (boats), heatSource × tunnel dwellers 14 and × dungeon scarecrows 12, radiation × dungeon
scarecrows 8 (NPC movement, no AI on ours). Left for plugins: TriggerParent × DroppedItem, TriggerParentEnclosed,
TriggerEnsnare, TinCanAlarm detection (1–4 each; new kinds need `--host`).

### plugins43 next
- If the PhysX line lands body-static touches, call `stack_hooks::world_item_collided` from them as well (vanilla's
  OnCollision fires for statics with hitEntity null).
- Small trigger kinds above.
- OnEntityKill ProjectileWeaponMod/BaseProjectile ~3× and BaseLauncher 19/0 on ours (OnEntitySpawned too): bot gives differ
  per run, so check with RSF_HOOK_CALLERS before calling it a gap.

## plugins42

Branch `fix-plugins42` (worktree rf-plugins5), origin/master a71550cc merged in. ABI 18 unchanged.
**Needs `--host`**: RsfHost (WorldHooks names) and the stand-in (`Impl/ServerInfo.cs`) changed. Builds and scripts:
`out/plugins42/` (same tools as plugins41's, paths moved).

- Kicks 15/0: not plugins. Our reference patcher boxed literal hook args with `Import(typeof(bool))`, which
  resolves to the patcher's .NET 10 CoreLib, so the patched DoDemolish/DoImmediateDemolish (and
  OnTeamMemberInvite) threw TypeLoadException → "RPC Error" kick. `tools/oxide-ref/patches/Oxide.Patcher.patch`
  now uses `TypeSystem.Boolean`. The shared reference is rebuilt (patcher patch rust install verify), and run7 has
  1 kick: a real vanilla NRE in PhoneController.Server_RemoveSavedNumber. **Refs run1–6 are stale for any
  hook a bot's demolish or rejoin touches** (OnItemDropped, CanCombineDroppedItem, OnPlayerSleep…): compare against run7.
- OnItemDropped: hooks fired inside a routed body (SimpleLoot's PopulateLoot → GenerateScrap → Drop) never reached
  Oxide. `PluginHost::lent` read a thread-local the boot thread set, but the sim runs on another thread. `frame` now sets
  it. Nested entity hooks also keep the outer call's pending effects (`outbox::own_effects`).
- OnServerInformationUpdated (2 s, then every 30 s; `server_hooks::server_information`), and SteamServer.GameTags
  without a Steam server (RustCore appends to it: that was an NRE).

| hook | run7 (fixed ref) | ref4 | r1 (pre-GameTags) | r2 |
|---|---|---|---|---|
| OnItemDropped / CanCombineDroppedItem | 163/1 | 250/384 | 150/0 | 160/1 |
| OnServerInformationUpdated | 10 | 9 | 9 | 10 |
| OnPlayerKicked | 1 | 15 | 0 | 0 |

### plugins42 next
- Scientists in radiation zones: `out/oxide-ref/run7/tap/probe.jsonl` has vanilla's 22 ScientistNPC.ServerInit positions
  and the TriggerBase enters/leaves (`this.name` "trigger" = TriggerRadiation, 55; "NoRespawnZone", 12). The floats are
  written as `"0x…"` bit strings (decode before rounding). Not yet compared with ours (`out/plugins42/sci.sh`;
  ours' side needs `rt-boot.sh` det-spawns + `prefab-names.json`). If the cause is spawn-group placement → NPC line.
- Ours' dropped items never call DroppedItem.OnCollision in a soak (trace `out/plugins42/trace-merge.toml`). Moot for
  counts against run7 (1 combine), but check that the overflow scrap stacks the way vanilla's does.
- Kick at PhoneController.Server_RemoveSavedNumber (vanilla NRE): check ours' answer (telephone RPCs).
- Re-run `cmp.sh` refs against run7: OnEntityEnter, OnPlayerSleep and the other gaps may have moved too.

# plugins41 (older)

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
