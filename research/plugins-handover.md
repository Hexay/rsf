# Oxide plugin host: handover (2026-11-18, fix-plugins32, plugins34 pass)

Branch `fix-plugins32` (from fix-plugins31 fa705108; origin/master 048e10fb already in), worktree
`/srv/agents/work/rf-plugins5`. **ABI 18, unchanged.** Stand-in and host both changed, so the merge
needs `task plugins:build` from the merged tree before the plugin test:
- Stand-in: `Standin/Impl/Routed.cs` (GrowableEntity RPC_PickFruit/TakeClone/RemoveDying and
  their `*All` forms, `Sites` keys).
- RsfHost: `RoutingMore.cs` (growable gates and slots), `Entities.cs` (proxy type by simple name,
  else typeChain), `ContainerSync.cs` (IndustrialCrafter inventory).
Branch builds: `out/plugins34/standin`, `out/plugins34/host`. Truth: no installs.
Pushed ungated. Checks (`out/plugins34/test.sh`): plugins server test, gate clippy set, rsf-plugins /
rsf-deploy tests, porttags lint.

## Done in this pass

- Goal 1: OnItemSplit in ItemContainer.Take. `item::take` takes a `Split` callback instead of
  `new_uid`. `stack_hooks::take_split` dry-runs the take on a copy of the containers (only when
  subscribed) to find the one split, then asks the hook with the world free. That is exact, because
  vanilla splits mid-scan before it removes anything. Callers: `building::pay::take` (build, upgrade,
  repair costs), `craft::take::collect_ingredients` (moved out of crafter.rs, per ingredient), and
  `privilege::pay` (upkeep).
- Goal 1b: OnMaxStackable placements. `loot/place.rs` (split out of loot/mod.rs, which was 304
  lines) has `move_to_gated` and `move_or_remove(owner)` through `stack_hooks::settle_max`. They
  cover turret reload, the quarry hopper, car storage, liquid start and boat fuel. Vending and
  mailbox stock go through `vending_items::stock_gate`. Not covered: item contents and containers
  with no entity yet (corpses, drop bags, loot spawns).
- Goal 2: the plugin fixture has a cow (`livestock::patch_truth` via
  `building_fixture::content_patched`). The test exposed a host gap: truth names types without a
  namespace (`Cow`), so cows were BaseEntity proxies and the TryMilk/MilkedAmount routes never ran.
  `Entities.LoadPrefabs` now resolves by simple name, else the nearest concrete typeChain entry. The
  fixture cow uses vanilla's prefab id (1272743192), because proxy types come from the real
  entities.json. `harmony_more.rs` `milk` checks the postfix amount (3) and the prefix cooldown (60).
- Goal 3: AutoPlant routed. GrowableEntity gates (`route_entity::growable`, `farming::rpc::on_rpc`)
  and `*All` calls (`farming::rpc::run_unrouted`). Test: `harmony_more.rs` `pick`.
- Soak found that the IndustrialCrafter inventory wasn't mirrored (QuickSort NRE when a bot opened
  one). Added to ContainerSync.
- Goal 4: compile failures classified (`out/plugins33/final/load500/load.json`, 98 plugins). All of
  them are vanilla 26139947 API drift, not stand-in gaps. Checked against the decompile and the
  Oxide source (no compat shims there):
  - removed members: 41 (BaseEntity.SetFlag replaced by FlagsUpdateScope, ClientRPCPlayer,
    SendFullSnapshot, PlayerInventory.AllItems, ItemCraftTask.owner, ...)
  - other signatures: 24
  - id types (NetworkableId, ItemId, FileStorage): 14
  - `Arg.Args` / `FullString` as StringView: 11
  - Pool.GetList / FreeList: 5
  - dependency-only: 3

  The one environment issue is MonumentAddons: `string.Join("/", ArraySegment<string>)` is
  ambiguous against .NET 9's `params ReadOnlySpan` overload. Mono has no such overload. A fix means
  compiling plugins against a Mono-shaped BCL surface (`dotnet/oxide/Oxide.CSharp/RoslynCompiler.cs`
  FrameworkPaths), which is large for one plugin. Fixing the biggest bucket would need compat shims
  that make outdated plugins load on ours but not on vanilla, so it was not done.

## Results

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins33 final (`out/plugins33/final`) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins34 final (`out/plugins34/final2`) | 373 | 390 | 17 | 10 | 98 | 0 |

- Soak: 4 errors (the baseline set), 0 stand-in hits.
- Audit: 221/352 subscribed hooks fired. The new work is Harmony sites and partial-site coverage,
  not new hook names.
- Filtered regress (`out/plugins34/regress1.log`): 9/9 PASS. Entries: hackcrate-loot,
  building-demolish-s1, quarry-run, turret-flap-s12, clocks2-vending-r1, decay-foundation-s24,
  wtimers-compost-s34, held-loot-s39, clocks-s5.

## Next

- CanPurchaseItem (2 subscribers): VendingMachine.DoTransaction after RecordSaleAnalytics. Its item
  is the split part, which our `give_sold` creates inside the stock closure, so the hook needs that
  part as a loose proxy first. The opj's InjectionIndex is for 2636, so don't trust it on 26139947.
- OnEntityReskin: blocked, because the SprayCan reskin itself is unported.
- CanEquipItem `true` case: a door into belt slot 4 is still refused (TODO in
  `tests/plugins/devices.rs`).
- OnMaxStackable in item contents (`item::contents::move_into`): needs owner resolution for nested
  containers.
- No port: OnNpcTarget, OnEntitySaved, OnMapMarkerAdded, OnSamSiteTarget, OnExcavatorGather,
  OnBackpackDrop, clan hooks (IClan args).
- The proxy-type change gives more entities specific types. Watch soak for null mirrored fields on
  newly typed proxies (as with IndustrialCrafter).
- Older notes: `git show fa705108:research/plugins-handover.md`.

## Tools

- `out/plugins34/build.sh [host|hostonly]`, `bins.sh`, `test.sh [quick]`,
  `verify.sh <tag> <host> <bindir>`, `audit.sh`; `out/plugins28/opj.py <Hook>...`.
- The plugin test's Oxide log: `/tmp/rsf-server-plugins-<pid>/oxide/logs/`.
- ilspycmd needs `DOTNET_ROLL_FORWARD=Major`. `-il -t` dumps the whole assembly (2.4M lines), so
  write it to out/, not the tmpfs scratchpad.
