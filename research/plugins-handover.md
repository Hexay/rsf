# Oxide plugin host: handover (2026-11-18, fix-plugins35, plugins37 pass)

Branch `fix-plugins35` (from fix-plugins34-pin 047e4c0b), worktree `/srv/agents/work/rf-plugins5`.
**ABI 18, unchanged** (new hooks are by name; stand-in unchanged). RsfHost changed (`WorldHooks.cs`,
`PlayerHooks.cs`, `EntityHooks.cs`, `Entities.cs`): the merge needs `task plugins:build` from the
merged tree before the plugin test. Branch builds: `out/plugins37/host`, `host-counts`, `bin`.
Pushed ungated. Checks (`out/plugins37/test.sh`): plugins server test, gate clippy set,
rsf-plugins / rsf-deploy tests, porttags lint.

## Done in this pass

- Goal 1: `io::plugin_hooks` has no unsafe left. Deferring the hooks past the IO pass does not
  fit: both cancel their caller on non-null (UpdateFromInput returns, SetIsOnline skips the
  toggle), so they run inline. `plugin_hooks::scope` moves the world into an
  `Arc<Mutex<World>>` for the scope when OnInputUpdate/OnTurretToggle are subscribed (a spare
  empty world sits in the caller's slot, reused; a drop guard puts it back, also on unwind);
  `ServerEnv` and the hooks lock it per call, an overlapping lock panics. Unsubscribed: the
  plain `&mut World`, no swap. Tests: `io::plugin_hooks::tests` (world comes back with its id,
  overlap panics) + the existing OnInputUpdate test through `with_io`.
- Goal 2: call sites (docs/server/PLUGINS-HOOKS.md rows):
  - OnEntitySaved: `entity::net_cache::plugin_saved` in `send_asked_snapshot` when nothing is
    cached for the viewer (vanilla's ToStream runs once per cache fill); the proto goes to the
    host as a `ProtoBuf.Entity` in a SaveInfo (`forConnection` = viewer's), an edit comes back
    and a cached send repeats it (`PluginSaved`).
  - OnClientAuth (`plugins::client_auth`, handshake before the protocol checks; the username a
    plugin sets is kept), CanAffordToPlace (`do_build_msg`, constructions only),
    OnPlayerColliderEnable (ServerInit, RespawnAt, loaded sleepers, players present at boot),
    OnEntityLeave (+ Enter for TriggerWorkbench via `trigger_hooks::moved`, TriggerParent enter /
    leave, leaves out of `admit`), LootFill.DelayFill's OnLootSpawn (flag 1 = LootFill).
  - QuickSort OnLootEntity NRE seen in a soak: IndustrialCrafter's `IItemContainerEntity.inventory`
    reads the field without a sync; the proxy refresh now syncs it (`Entities.cs`).
- Goal 3: OnNpcTarget for Gen2 animals: `animal::brain::npc_target::ask` asks the plugins before
  each sense pass (near ids + target), FindTarget and Hurt, only for ids passing the rest of
  CanTarget; rsf-ai reads the answer as `Facts::plugin_refused` (no closure through rsf-ai).
- Goal 4: the BlueprintShare OnItemAction NRE is not ours: the auto bot sent `ItemCmd "study"`
  on a non-blueprint item (uid 23265, `out/plugins36/counts/soak/bots-auto.log`); vanilla fires
  OnItemAction there too and `blueprintTargetDef` is null for a non-blueprint. Not repeated in
  `out/plugins37/base1` (that run had the QuickSort one instead, fixed above).
- Tests: `tests/plugins/saves.rs` (RsfSaves: every new hook's arguments and answer).

## Results

Counted soak `out/plugins37/final1` (312a6126 bins, host-counts) vs `out/oxide-ref/run1`:
4 errors (StackSizeController Unload NRE + 3 unity), all also on the reference; no BlueprintShare
or QuickSort NRE. Ref / ours: OnEntitySaved 11371 / 10467, OnClientAuth 23 / 20 (= connects
23 / 20), CanAffordToPlace 42 / 63, OnPlayerColliderEnable 185 / 17, OnEntityEnter 218 / 5,
OnEntityLeave 100 / 2, CanEntityBeTargeted 55 / 1, OnMaxStackable 4610 / 138, OnLootSpawn
1178 / 0, CanCombineDroppedItem 407 / 0. The first three are within bot noise. Collider: the reference's
185 exceeds ServerInit + respawns, so Oxide's hook sits before the enabled guard; the
StartSleeping / EndSleeping callers (rsre xref) were added after that soak (fire only; not
re-soaked; NPC ServerInit is still unhooked). Enter/Leave and CanEntityBeTargeted follow
the unhooked trigger kinds (Next).

## Next

- OnMaxStackable (ref 4610): the Gate fires once per unique question (container, item, amount,
  native), vanilla per call; unported callers: Item.CanStack (`ItemContainers::can_stack`),
  ItemContainer.AddItem (`contents::move_into`), IsFull / HasPartialStack / GetIdealPickupContainer,
  DroppedItem.OnCollision, ResourceDispenser splits, conveyor/crafter/turret paths. Routing
  CanStack through the gate adds nothing while asks dedupe.
- OnLootSpawn (ref 1178): the bigmap world (2026/2000) has no spawn-group data in truth ("spawn
  groups: data is for world 12345/1000"), so no monument crates spawn on ours; needs a bigmap
  truth dump (shared truth: not written here).
- CanCombineDroppedItem / OnItemDropped (ref 407 / 264): ported; ours sees few drops (bots barely
  send ItemCmd drop on either side): find what drops on the reference.
- OnEntityEnter/Leave: comfort/temperature (no membership kept), safe zone (no owner entity),
  radiation, ladder, water triggers are not hooked.
- OnNpcTarget: HumanNPC.GetBestTarget, BaseNpc.GetWantsToAttack, WildlifeHazard, BoatAI sites.
- OnTechTreeNodeUnlock(ed), OnEntityReskin(ned), and the "No port" list of
  `git show 047e4c0b:research/plugins-handover.md`.

## Tools

- `out/plugins37/build.sh hostonly` (host from this tree; stand-in = `out/plugins36/standin`),
  `bins.sh`, `test.sh [quick]`, `build-counts.sh` (hook-counts patch applied to the shared
  `out/oxide-src/Oxide.Core` only for that build, reverted after), `soak-counts.sh <tag> <host>
  <bindir>` → `out/plugins37/<tag>/hook-counts.tsv`.
- Reference: `tools/oxide-ref/build.sh`, `soak.sh`; outputs `out/oxide-ref/` (run1 = the
  yardstick). Compare: `join -t$'\t' <(sort a.tsv) <(sort b.tsv)`.
