# Oxide plugin host: handover (2026-11-13, fix-plugins11)

Branch `fix-plugins11`, worktree `/srv/agents/work/rf-plugins5`. ABI is **11** (`HookAbi`
text/bytes, `ItemInfo.held`): after the merge the shared `out/plugins/26139947` needs
`task plugins:build`. Branch-local host: `out/plugins11/host` (STANDIN=out/plugins11/standin).
How it works: `docs/server/PLUGINS.md`; hook sites: `docs/server/PLUGINS-HOOKS.md`; Harmony
routing and plugin calls: `docs/server/PLUGINS-HARMONY.md`.

## State

- Top-200 load (`out/plugins11/load200`, ABI 11): 156/200 load, ok 149, degraded 7, same as on
  fix-plugins10. This round's members matter at runtime (they threw when called), not at load.
  Degraded = first-run config notices, missing dependencies, BuildingSkins (needs ImageLibrary,
  which doesn't compile on 26139947). The 34 compile failures are plugins for other builds.
- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`;
  the kept root's `logs/` has stack traces and `Puts` output (delete it afterwards).
- Wider corpus: `task modscan PLUGINS=out/modscan/src/oxide-top500 MODSCANOUT=<dir>` (top 500
  + the 66 HarmonyMods sample). Ranking stand-in members that still throw = usage.json `Uses` ×
  the stand-in's `members.tsv` rows whose every overload is `throw`.

## Done on fix-plugins11

- StandinGen gives impl members vanilla's virtual-ness (`ImplVirtual.cs`), so `BaseEntity.Spawn`
  is overridable again. `report.txt` lists vanilla-overridable members that aren't (0 now).
- Plugin calls that queue our port (PLUGINS-HARMONY.md § Plugin calls): SetParent (server
  parenting in `children::parenting`, before or after Spawn; the proxy Transform has a
  hierarchy), BaseCombatEntity.Hurt (`combat::hurt_call`), EndLooting / PlayerLoot.Clear,
  EnsureDismounted. HeldEntity.GetItem works over `ItemInfo.held`.
- Hook sites: OnPlayerLootEnd, OnPlayerInput, OnPlayerVoice, OnLootSpawn, CanUseLockedEntity,
  OnItemAction, CanCraft, OnItemCraft, OnItemCraftFinished (ItemCraftTask proxy: blueprint,
  taskid, amount, skin; this build's task has no `owner`).
- Harmony routing: ItemCrafter.GetScaledDuration (query; InstantCraft, GatherManager) and
  CollectibleEntity.DoPickup (GatherManager).

## Known gaps from this round

- OnLootSpawn: a non-null cancel is honoured, but a plugin's own container fill stays in the proxy
  because loot containers are not mirrored. BetterLoot-style plugins leave crates empty.
- OnPlayerVoice fires, but voice is not relayed (`conn/voice.rs` TODO).
- SetParent bones use the parent's root transform; no bone poses.

## Remaining (ranked, 2026-11-13, top 500 + HarmonyMods sample)

- Throwing members: IItemContainerEntity.inventory 11, Component.SendMessage 11,
  BasePlayer.DismountPlayer 9, BasePlayer.Die 9, BaseOven.StartCooking/StopCooking 8/7.
- Hooks with no fire site: OnPlayerViolation 9, OnNpcTarget 9, OnStructureRepair 9,
  OnItemRemovedFromContainer / OnPlayerRespawn / CanAcceptItem / OnItemDeployed / OnItemUse /
  OnFuelConsume / OnItemAddedToContainer / OnGrowableGather 8 each.
- Harmony: the HarmonyMods sample patches 137 distinct methods, none in more than 2 mods.
  Routed now: the earlier 5 plus GetScaledDuration and DoPickup. Next: ResourceDispenser.
  GiveResourceFromItem / AssignFinishBonus, Chat.sayImpl / Broadcast, BasePlayer.PlayerInit,
  SaveRestore.Load / DoAutomatedSave.
- Loot container write-back (blocks OnLootSpawn fills and IItemContainerEntity.inventory edits).
- Older: truth re-extract for monument display phrases; TerrainPath roads/rails; hooks needing a
  player entity are skipped without one; hooks inside a managed call are skipped; inventory
  write-back beyond GiveItem; net_env not spawned without a save (entity/global.rs TODO).
