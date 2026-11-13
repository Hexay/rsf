# Oxide plugin host: handover (2026-11-13, fix-plugins10)

Branch `fix-plugins10`, worktree `/srv/agents/work/rf-plugins5`. ABI is **10** (`HostApi.physics`,
`nav_sample`, `spawn`): after the merge the shared `out/plugins/26139947` needs
`task plugins:build`. Branch-local host: `out/plugins10/host` (STANDIN=out/plugins10/standin).
How it works: `docs/server/PLUGINS.md`; hook sites: `docs/server/PLUGINS-HOOKS.md`.

## State

- Top-200 load (`out/plugins10/load200`, ABI 10): 156/200 load, ok 149, degraded 7 (fix-plugins9:
  155 / ok 146). Degraded = first-run config notices, missing dependencies, BuildingSkins (needs
  ImageLibrary, which doesn't compile on 26139947). The 10 failures are missing dependencies,
  the Discord extension, or an API key; the 34 compile failures are plugins for other builds.
- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`;
  the kept root's `logs/` has stack traces and `Puts` output (delete it afterwards).
- Wider corpus: `task modscan PLUGINS=out/modscan/src/oxide-top500 MODSCANOUT=out/plugins10/modscan500`
  (top 500 + the 66 HarmonyMods sample in one usage.json). Ranking stand-in members that still
  throw = usage.json `Uses` × the stand-in's `members.tsv` rows whose every overload is `throw`.

## Done on fix-plugins10

- Physics/PhysicsScene queries and `NavMesh.SamplePosition` over rsf-physics / rsf-nav;
  `serverEntities`; trivial component ctors (TriggerBase subclasses); outbound HTTP sink (nothing
  leaves the machine); ClearNight's EnvSync (serverEntities was never filled; plugin-load now has
  a fresh world's important entities).
- Goal-2 members by corpus rank: CreateEntity + Spawn (real server spawn, 88 mods), and
  SendNetworkUpdate, SetPlayerFlag, Command, SetFlagLocal, collider/rigidbody settings,
  ColorUtility, InvokeRandomized/InvokeHandler, Transform pose helpers, Application.dataPath,
  BasePlayer.MaxHealth. Overrides of a served base member no longer throw (`BaseHasImpl`).
- HarmonyMods/*.dll load at boot through vanilla's HarmonyLoader (sample mod in
  `dotnet/HarmonyModSample`, tested in `tests/plugins/world.rs`).
- CanPickupEntity at `base::pickup::pickup_start`.

## Remaining (ranked, 2026-11-13, top 500 + HarmonyMods sample)

- Throwing members: BaseEntity.SetParent 54 (needs parenting on the server), HeldEntity.GetItem
  25 (needs `ownerItemUID` on the proxy + `PlayerInventory.FindItemByUID`), BasePlayer.EndLooting
  23 and PlayerLoot.Clear 11 (open loot panel not mirrored), BaseCombatEntity.Hurt 13,
  EnsureDismounted 12 / DismountPlayer 9, IItemContainerEntity.inventory 11,
  Component.SendMessage 11, BasePlayer.Die 9, BaseOven.StartCooking/StopCooking 8/7.
- Hooks plugins implement with no fire site (mods implementing it): OnPlayerLootEnd 13,
  OnPlayerInput 12, OnPlayerVoice 11, OnItemCraftFinished 11, OnLootSpawn 10, OnPlayerViolation 9,
  OnItemAction 9, CanCraft 9, CanUseLockedEntity 9, OnNpcTarget 9, OnStructureRepair 9,
  OnItemRemovedFromContainer / OnPlayerRespawn / CanAcceptItem / OnItemDeployed / OnItemUse /
  OnFuelConsume / OnItemAddedToContainer / OnGrowableGather / OnItemCraft 8 each. Fired =
  string literals in rsf-server/rsf-plugins/RsfHost + the `hooks!` list + what Oxide.Rust's
  `[HookMethod]` handlers call. Craft hooks need an `ItemCraftTask` proxy.
- Harmony: patches reach server code only at the 5 routed sites. The HarmonyMods sample patches
  137 distinct methods, none in more than 2 mods: top were ResourceDispenser.GiveResourceFromItem /
  AssignFinishBonus, CollectibleEntity.DoPickup, ItemCrafter.GetScaledDuration, Chat.sayImpl /
  Broadcast, BasePlayer.PlayerInit, SaveRestore.Load / DoAutomatedSave. Routing grows per target.
- Older: truth re-extract for monument display phrases; TerrainPath roads/rails; hooks needing a
  player entity skipped without one; hooks inside a managed call skipped; inventory write-back
  beyond GiveItem; net_env not spawned without a save (entity/global.rs TODO).
