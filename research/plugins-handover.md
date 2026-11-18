# Oxide plugin host: handover (2026-11-18, fix-plugins31, plugins33 pass)

Branch `fix-plugins31` (from fix-plugins30 9251547e, plus origin/master and the batch 14/15 pins:
gatherfarm10, events35, vehicles27b, npc33m, plugins29, io29, gatherfarm11, tool1, gatherfarm12),
worktree `/srv/agents/work/rf-plugins5`. **ABI 18** (was 17: `HostApi.livestock`). The stand-in
and the host both changed, so the merge needs `task plugins:build` from the merged tree before the
plugin test:
- Stand-in: `Standin/Impl/Routed.cs` (Cow.TryMilk, Cow.MilkedAmount, BaseOven.CanRunWithNoFuel
  bodies; the getter is public, like every stand-in member).
- RsfHost: `RoutingMore.cs` (the three sites; `OriginalMore` takes the instance), `Routing.cs`,
  `HostApi.cs`/`Native.cs`/`NativeQueries.cs` (livestock), `Entities.cs` (the Genes/IsMale
  mirror), `ItemHooks.cs` (CanEquipItem).
Branch builds: stand-in `out/plugins33/standin`, host `out/plugins33/host`. Truth: no installs.
Pushed ungated. Checks (`out/plugins33/test.sh`): plugins server test, gate clippy set, rsf-plugins /
rsf-deploy tests, porttags lint.

## Done in this pass

- Goal 0: the merge. In `loot/deposit.rs`, `place` takes both io29's `defs` (first free slot
  CanMoveTo accepts, the bp_target stack match) and plugins30's OnMaxStackable `gate`. Unpatched
  it behaves exactly as io29's. Filtered regress, 15 entries: 13 PASS. netids-containers-s30 and
  wtimers-lootunsaved-s30 went to 52/167 (pinned 54/166). Bisected to io29's own change:
  origin/fix-io29-pin alone gives the same, the merge just before io29 PASSes.
- Goal 1: `vehicle/hurt.rs` split. The trigger set, boxes, hosts and overlap moved to
  `vehicle/hurt_volume.rs` (220 + 107 lines). No behaviour change: the vehicles/hurt regress
  entries PASS.
- Goal 2: Harmony one-mod targets ranked by top-500 downloads (list in PLUGINS-HARMONY.md).
  - Routed: BetterLoot's Cow.TryMilk (a gate whose body reads `MilkCooldown` as the prefixes left
    it, `f[0]`) and Cow.MilkedAmount (a query inside TryMilk's body). NightLantern's
    BaseOven.get_CanRunWithNoFuel (a query; `OvenEnv::route_can_run_with_no_fuel`; BaseOven's own
    only).
  - Field mirror: a livestock proxy's `Genes` and `IsMale` come from the server, so the stand-in's
    GeneScale and Expressed are vanilla's.
  - Tests: `harmony_more.rs` `no_fuel`. The Cow sites are only checked patched, because the
    plugin fixture has no cow.
- Goal 3: CanEquipItem (2 subscribers), answered in CanWearItem's gate (`Gate::wear` on the
  belt). Audit: 220 → 221 of 352 fired; unfired subscriptions 202 → 200.
- Filtered regress after goals 1 and 2, 12 entries (livestock, ovens, fire, hurt/vehicles;
  `out/plugins33/regress1.log`): 11 PASS. sja2-firespread-s35 at 278>277 is the known
  vehicles27 Reserved7 pin diff, accepted on vehicles27b.

## Results

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins32 final (02adadd7) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins33 final (0bef9efa, `out/plugins33/final`) | 373 | 390 | 17 | 10 | 98 | 0 |

- 78-plugin soak (port 29730): 4 errors, the baseline set. 0 stand-in hits.
- origin/master 048e10fb (batch 14, with the io29b/tool1b/vehicles27b accepts) is merged on top.

## Next

- ItemContainer.Take's OnItemSplit: vanilla's Take does call `SplitItem`. `item::take` needs a
  splitter callback in place of `new_uid`, across 15 callers.
- OnMaxStackable at the single-container placements (contents/vending `move_into`, `loot::place`,
  turret reload, boat fuel).
- CanEquipItem `true` case: a door into belt slot 4 is still refused after the hook (see the TODO
  in `tests/plugins/devices.rs`).
- AutoPlant (rank 209): GrowableEntity.RPC_PickFruit/TakeClone/RemoveDying prefixes that call the
  `*All` RPCs. Needs gates with RPCMessage, like SVSwitch, plus Calls for the `*All` RPCs.
- BetterLoot's remaining patches (Sheep, TryGetYield, timer fields in Save/Load) are blocked:
  Sheep.Shear is unported.
- No port: OnNpcTarget, OnEntitySaved, OnMapMarkerAdded, OnSamSiteTarget, OnExcavatorGather,
  OnBackpackDrop (death backpack TODO), clan hooks (IClan args). `loot/mod.rs` is 304 lines: split
  it before OnContainerDropItems goes there.
- Older notes: `git show 9251547e:research/plugins-handover.md`.

## Tools

- `out/plugins33/build.sh [host|hostonly]`, `bins.sh`, `test.sh [quick]`,
  `verify.sh <tag> <host> <bindir>`, `audit.sh`; `out/plugins28/opj.py <Hook>...`.
- The plugin test's Oxide log: `/tmp/rsf-server-plugins-<pid>/oxide/logs/`.
