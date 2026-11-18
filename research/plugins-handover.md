# Oxide plugin host: handover (2026-11-18, fix-plugins30, plugins32 pass)

Branch `fix-plugins30` (from fix-plugins29 30a4c32e; origin/master e21ff79b merged, batch 14 not
yet landed), worktree `/srv/agents/work/rf-plugins5`. ABI **17**, unchanged (new hooks are
name-mapped). The host changed, the stand-in did not, so the merge needs a host rebuild
(`task plugins:build`) from the merged tree before the plugin test:
- RsfHost: `WorldHooks.cs` (OnEventTrigger's TriggeredEventPrefab, CanNetworkTo, OnEntityEnter's
  trigger components), `ItemHooks.cs` (OnItemSplit, OnMaxStackable), `GatherBuild.cs` +
  `EntityHooks.cs` (OnSurveyGather).
Branch builds: stand-in `out/plugins32/standin`, host `out/plugins32/host`. Truth: no installs.
Pushed ungated. Checks (`out/plugins32/test.sh`): plugins server test, gate clippy set
`--profile sim -D warnings`, `cargo test -p rsf-plugins -p rsf-deploy`, porttags lint.

## Done in this pass

- Goal 1, the blocked hooks, at vanilla's points (PLUGINS-HOOKS.md rows after OnPlayerTick):
  - OnEventTrigger: EventSchedule.Trigger's pick, before RunEvent. The host keeps one
    TriggeredEventPrefab per (schedule, target), named the schedule prefab's path.
  - CanNetworkTo: `entity::save::should_network_to` now takes `&mut World` and asks first. The
    pure check is `should_network_to_native`. SendEntityUpdates asks at gather time and sends
    through `send_asked_snapshot`, so a pair is never asked twice.
  - OnItemSplit: `plugins::stack_hooks::item_split` is called where the world is available,
    before the pure split (`Containers::split_with` / `item::give::split_item` with a
    `SplitAnswer`). Sites: MoveItem (player and box deposit), ItemCmd drop, vending take, and the
    box, corpse, sleeper and oven loot moves. A loot source ends at
    `SplitAnswer::source_after` = what the plugin left plus what did not fit. Not wired:
    ItemContainer.Take (`item::take`, 15 callers with an id callback, no world).
  - OnMaxStackable: `Gate::max_stack` (settled like CanAcceptItem) in MoveToContainer's two
    stack tests and the box deposit's `place`, plus MoveItem's clamp directly. Not wired:
    Item.CanStack's internal max, item contents/vending `move_into`, `loot::place`, turret
    reload, boat fuel.
  - OnEntityEnter: `trigger_hooks::admit` at the autoturret and sentry TargetTrigger scans and at
    the vehicle TriggerHurtNotChild steps. A refused entity stays out of the contents, unasked,
    until it leaves. The host adds TargetTrigger / TriggerHurtNotChild (`SourceEntity` = the
    vehicle) to the owner's GameObject. Not wired: TriggerWorkbench, TriggerParent, comfort and
    temperature, elevator and detection triggers.
- Goal 2: OnSurveyGather (2 subscribers). The charge's view is taken before Explode kills it
  (`hooks::call_as`). The next subscribed unfired hooks have no port (see Next).
- Goal 3: not reached.
- Audit (`out/plugins32/audit.sh`): subscribed and fired 214 → 220 of 352; unfired
  subscriptions 226 → 202.
- Filtered regress, 22 entries (loot, corpses, sleepers, drops, vending, turrets, vehicles, events,
  uids; `out/plugins32/regress0.log`): 22 PASS.

## Results

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins31 final (fadd5dbf) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins32 final (02adadd7, `out/plugins32/final`) | 373 | 390 | 17 | 10 | 98 | 0 |

- 78-plugin soak (port 29730): 4 errors, the baseline set. 0 stand-in hits.

## Next

- Finish the partial sites above (Take's split needs a splitter callback in place of `new_uid`;
  the single-container placements need a gate each).
- No port: OnNpcTarget, OnEntitySaved, OnMapMarkerAdded, OnSamSiteTarget, OnExcavatorGather,
  OnNpcConversationEnded, OnBonusItemDrop, OnFishCatch, OnItemRepair (RepairAnItem),
  OnPlayerSpectate*, OnRidableAnimalClaimed, OnRecyclerToggle; OnEntityReskin (no reskin).
- Harmony one-mod targets (goal 3) are untouched. Before: BetterLoot's livestock timers (no
  field mirror), ServerMgr.UpdateServerInformation (net thread), BasePlayer.OnAttacked (HitInfo).
- `vehicle/hurt.rs` is 314 lines (310 before this pass): split it.
- Older notes: `git show 30a4c32e:research/plugins-handover.md`.

## Tools

- `out/plugins32/build.sh [host|hostonly]`, `bins.sh`, `test.sh [quick]`,
  `verify.sh <tag> <host> <bindir>`, `audit.sh`; `out/plugins28/opj.py <Hook>...`.
- The plugin test's Oxide log: `/tmp/rsf-server-plugins-<pid>/oxide/logs/` (kept on failure;
  a test plugin that fails to compile shows only as a plugin-count mismatch).
