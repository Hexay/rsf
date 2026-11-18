# Oxide plugin host: handover (2026-11-18, fix-plugins34, plugins36 pass)

Branch `fix-plugins34` (from fix-plugins33 7617b40c), worktree `/srv/agents/work/rf-plugins5`.
**ABI 18, unchanged** (new hooks are by name). RsfHost changed (`InteractHooks.cs`, `DeviceHooks.cs`):
the merge needs `task plugins:build` from the merged tree before the plugin test.
Branch builds: `out/plugins36/standin`, `out/plugins36/host`. Truth: no installs.
Pushed ungated. Checks (`out/plugins36/test.sh`): plugins server test, gate clippy set, rsf-plugins /
rsf-deploy tests, porttags lint.

## Done in this pass

- Goal 1: hooks. Audit 224 → 229 of 352; unfired subscriptions 193 → 183.
  - CanPurchaseItem (2): VendingMachine.DoTransaction per sold part, before RecordSaleAnalytics
    (placement read from an Oxide-patched Assembly-CSharp). `VendingEnv::can_purchase`: a split
    part comes off the stock first and is held (`SoldPart`) for `give_sold`; non-null returns its
    bool (else false) with `transactionActive` left set, as vanilla.
  - OnInputUpdate (2), OnTurretToggle (2): rsf-io `HostHooks` on `Io::hooks`, lent by
    `io::plugin_hooks` while subscribed. The graph scopes share one `WorldPtr` between the hooks and
    `ServerEnv` (one raw borrow, never overlapping). Fires in `base::update_from_input`, so
    overrides that skip base never fire it, as vanilla.
  - OnExcavatorSuppliesRequest (1), OnExcavatorSuppliesRequested (3): RequestSupplies.
  - Tests: `tests/plugins/interact.rs` (direct calls; OnInputUpdate through `io::with_io`).
- Goal 2: vanilla+Oxide reference, built and run (how-to: docs/server/PLUGINS.md § Vanilla+Oxide
  reference; recipe `tools/oxide-ref/`). Oxide.Rust aa85087: 869/869 hooks patched into 26139947.
  Reference run `out/oxide-ref/run1`; ours with counts `out/plugins36/counts`.
  - Errors: all 4 of our soak's baseline errors appear on the reference too (StackSizeController
    Unload NRE in GetVanillaStackSize; Kits/ServerRewards PlayerDLCAPI; ServerRewards ImageLibrary).
    The reference has no plugin error we lack. Ours this run also logged one BlueprintShare
    OnItemAction NRE (not in plugins35/36 final soaks nor the reference): flaky, unexplained.
  - Reference-only noise our soak.md does not count: 79 warnings (config generation, command
    overrides), "[Start Protection] Waiting for ImageLibrary" ×27, ServerRewards data conversion.
  - Hook counts (same bots; OnPlayerConnected 23 ref / 21 ours, OnPlayerTick 20780 / 30756):
    fired on the reference, never on ours: OnEntitySaved (11371), OnLootSpawn (1178),
    CanCombineDroppedItem (407), OnPlayerColliderEnable (185), OnEntityLeave (100),
    CanEntityBeTargeted (55), CanAffordToPlace (42), OnClientAuth (23), OnPlayerSetInfo (23),
    OnPlayerKicked (15), OnNpcDuck (9), OnServerInformationUpdated (9), OnServerUserSet/Remove (5),
    OnTimedExplosiveExplode (2), OnCorpsePopulate, OnCuiDraggableDrag, OnItemPickup,
    OnSwitchToggle, OnTurretAuthorize (1). OnRconCommand (6) is the reference's RCON grants.
    Ours far below: OnEntityEnter 218/3, OnItemDropped 264/10, OnMaxStackable 4610/171,
    CanMountEntity 18/2, OnItemRemovedFromContainer 3989/579, CanStackItem 830/170,
    OnItemAddedToContainer 8439/1768, OnTick 2545/483. Ours above: IOnBasePlayerHurt 30/147,
    OnEntityTakeDamage 74/157. `IOn*` differ by design. Joined table: `out/plugins36/counts/`
    vs `out/oxide-ref/run1/hook-counts.tsv` (`join` on hook name).
- Goal 3: the load check keeps stacks (`load.json` `stacks`, load.md "Degraded and failed: logged
  stacks"). Measured on the top 500: of the 27 degraded/failed, 3 carry exception stacks
  (BuildingSkins, StatisticsDB, CustomSpawnPoints); the other 28 errors are logged messages with
  no exception (missing dependency, config notices, load order), so they have no stack.

## Results

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins35 final (`out/plugins35/final`) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins36 final (`out/plugins36/final`) | 373 | 390 | 17 | 10 | 98 | 0 |

- Soak: 4 errors (baseline set), 0 stand-in hits.

## Next

- The hook-count gaps above, by count: OnEntitySaved (BaseNetworkable.ToStream; needs the proto
  as a managed SaveInfo), OnLootSpawn (fires at spawn only; the reference respawns loot the save
  restores, ours does not), CanCombineDroppedItem, OnPlayerColliderEnable, OnEntityEnter/Leave
  (triggers), the container add/remove/stack family (×4-6 fewer: check which moves skip them).
- OnNpcTarget (9): Gen2 `SenseComponent.CanTarget` (rsf-ai `senses.rs`, 10 call sites) after the
  player checks, before Observer; needs the same lending as `io::plugin_hooks` through rsf-ai
  (e.g. a `SightWorld` method) and the brain scope's world as a `WorldPtr`. BoatAI site: the
  plugins' `BaseEntity` parameter does not bind a BoatAI, so it reaches few.
- OnTechTreeNodeUnlock(ed), OnEntityReskin(ned): sites unported (tech trees not baked; reskin).
- BlueprintShare OnItemAction NRE: seen once in a counted soak; repeat to see if it is real.
- No port: OnMapMarkerAdded, OnSamSiteTarget, OnExcavatorGather, OnFishCatch, OnItemRepair,
  OnLootItem, CanSeeStash, OnBonusItemDrop, clan hooks. Older notes: `git show 7617b40c:research/plugins-handover.md`.

## Tools

- `out/plugins36/build.sh [host|hostonly]`, `bins.sh`, `test.sh [quick]`, `verify.sh <tag> <host> <bindir>`,
  `audit.sh`. Counting host: `out/plugins36/host-counts`.
- Reference: `tools/oxide-ref/build.sh`, `soak.sh`; outputs `out/oxide-ref/`.
- ilspycmd on an Oxide-patched DLL shows a hook's placement:
  `DOTNET_ROLL_FORWARD=Major ilspycmd -t <Type> -r <Managed> out/modscan/ref/oxide-patched/Assembly-CSharp.dll`
  (that DLL is a newer build: check the 26139947 decompile too).
