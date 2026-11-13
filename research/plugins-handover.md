# Oxide plugin host: handover (2026-11-13, fix-plugins12)

Branch `fix-plugins12`, worktree `/srv/agents/work/rf-plugins5`. ABI is **12** (`HostApi.container`
/ `set_container`); the stand-in changed too (`Standin/Impl/Containers.cs`), so the shared
`out/plugins/26139947` needs `task plugins:build` after the merge. Branch-local host:
`out/plugins12/host` (STANDIN=out/plugins12/standin). How it works: `docs/server/PLUGINS.md`; hook
sites: `docs/server/PLUGINS-HOOKS.md`; Harmony routing and plugin calls: `docs/server/PLUGINS-HARMONY.md`.

**Truth to install at merge:** `out/plugins12/truth/bones.json` → `out/truth/26139947/bones.json`
(BoneDump, `RSF_TRUTH_ONLY=bones`). Optional: without it a SetParent bone is the parent's root.

## Done on fix-plugins12

- Storage container mirror: `StorageContainer.inventory` reads the server's `LootInventory` once per
  managed call; a plugin's changes go back whole (`plugins/writes.rs apply_set`). OnLootSpawn applies
  them at once, before the vanilla refill decision (BetterLoot/MagicLoot fills reach crates;
  LootMultiplier-style later edits too). `tests/plugins/loot.rs`. Item definitions now carry
  `itemMods` (Item.OnChanged/Remove NRE'd without them).
- Voice relay (server parity): `conn::voice::received_voice`, port of BasePlayer.OnReceivedVoice
  (100 m, +50 VoiceRangeBoost, 8096-byte cap, speaker included). `tests/voice.rs`. Not checked
  against a vanilla capture yet: botfarm `mutate` sends raw VoiceData, so a repro window is the way.
- SetParent onto a bone: rest poses from truth bones.json (`truth::bones`, ReparentToTargetBone);
  the server player prefab has no Model, so a player's bone is its root (as vanilla).
- Flaky outbound-HTTP assertion in `tests/plugins/world.rs` now polls up to 100 frames.

## Known gaps

- Bone children do not follow a moving parent on the server (`entity::bounds::level` keeps the
  world pose for bone != 0); the proxy's local pose stays root-relative.
- Containers mirrored: StorageContainer only (not corpses, DroppedItemContainer, item contents).
  `LootContainer.PopulateLoot`/`SpawnLoot` still throw (SimpleLoot).

## Next (goal 4, not gated)

`out/plugins12/goal4-wip.patch` + `out/plugins12/SendMessage.cs` (managed side only, untested):
- Plugin calls BasePlayer.Die, BaseMountable.DismountPlayer, BaseOven.StartCooking/StopCooking
  (Calls.cs/Routed.cs/Routing.cs). Rust side to add: `sites.rs` keys (`BasePlayer.Die(HitInfo)`,
  `BaseMountable.DismountPlayer(BasePlayer,Boolean)`, `BaseOven.StartCooking()`, `…StopCooking()`),
  route.rs arm → calls.rs: `combat::wounded::die(e, None)`, `vehicle::dismount::dismount_player`
  (only if `mount::mounted_on(seat) == player`), `base::oven::start_cooking/stop_cooking`.
- `Component/GameObject.SendMessage` (reflection over the GameObject's MonoBehaviours).
- Hooks OnItemDeployed (`base::deployer::deploy_slot`, before `use_item_amount`; args deployer,
  parent, lock), OnGrowableGather (`farming::rpc::harvest`, before `pick_fruit`), OnPlayerRespawn
  (`entity::respawn::respawn` and `base::respawn::spawn_player`; needs `HookOut` to return
  `position` and `ints`: yaw as f32 bits in I0). Append the three to `rsf-plugins` `hooks!`.
- Not cheap: OnPlayerViolation (AddViolation lives in rsf-antihack, needs an env callback),
  OnStructureRepair (DoRepair is not ported), OnItemUse (`item::take::use_item` has no world),
  OnFuelConsume (inside rsf-deploy ovens; needs an env method), CanAcceptItem/OnItemAdded/Removed
  (every container op).
- Harmony routes still open: ResourceDispenser.GiveResourceFromItem / AssignFinishBonus,
  Chat.sayImpl / Broadcast, BasePlayer.PlayerInit, SaveRestore.Load / DoAutomatedSave.
- Top-200 load check not rerun this round (last, fix-plugins11: 156 load / 149 ok):
  `task modscan:load PLUGINS=out/modscan/src/oxide-top200 PLUGINHOST=out/plugins12/host LOADOUT=…`.
- Older: truth re-extract for monument display phrases; TerrainPath roads/rails; hooks needing a
  player entity are skipped without one; hooks inside a managed call are skipped; net_env not
  spawned without a save (entity/global.rs TODO).

## Tools

- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`.
- Plugin + voice tests against the branch host: `out/plugins12/t.sh [filters]`. A failed run keeps
  `/tmp/rsf-server-plugins-<pid>/oxide/logs` (plugin stack traces); delete it afterwards.
