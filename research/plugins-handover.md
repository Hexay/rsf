# Oxide plugin host: handover (2026-11-17, fix-plugins27, plugins29 pass)

Branch `fix-plugins27` (from fix-plugins26 0111c222; origin/master 107381ca = batch 10 merged),
worktree `/srv/agents/work/rf-plugins5`. ABI **17** (`ItemInfo` gained `blueprint_target` /
`data_int`; `abi.rs` + `RsfHost/Native.cs` + PLUGINS.md). RsfHost changed (InteractHooks,
ContainerSync, PlayerSync): the shared host needs `task plugins:build` from the merged tree before
the merge's plugin test. Stand-in unchanged. Truth: no new installs. Branch host
`out/plugins29/host` (stand-in `out/plugins28/standin`); `RSF_PLUGIN_TRUTH=out/plugins24/truth`.
Pushed ungated; checks run (`out/plugins29/test.sh`): plugins server test, gate clippy set
`--profile sim -D warnings` (incl. rsf-io), `cargo test -p rsf-plugins -p rsf-deploy`, porttags
lint; plus `cargo test -p rsf-vehicle --lib engine::`.

## Done in this pass

- RPC guard hooks at inline guards: ports that tested MaxDistance / IsVisible / IsVisibleTwoWay
  themselves (28 sites: doors, locks (CheckParent), lockers, bags, ovens, pickups, loot panels,
  corpses, sleepers, assist, drone, hammer, demolish, dud, farming, vine, mount, siege, catapult,
  ballista fuse, vehicle loot/push/attack heli/balloon, cupboard, vending admin panel) call
  `rpc_surface::guards::test(world, player, target, id, Guard)` / `test_named(.., "Method", ..)`,
  the dispatch's own test with its hook. Outcomes unchanged without a plugin (same functions,
  same order); the lock's parent now comes from `children::parent_of` (a lock's `Child` first).
- Engine hooks: `rsf_vehicle::env::Env::engine_hook` (default false) at
  VehicleEngineController.TryStartEngine (OnEngineStart after CanRunEngine, OnEngineStarted at the
  end; `try_start_engine` now takes the player), FinishStartingEngine (OnEngineStartFinished),
  StopEngine (OnEngineStop past IsOff, OnEngineStopped), MotorRowboat.EngineToggle(true)
  (Start/Started with `GetDriver()` = new `vehicle::driver`). Server side:
  `interact_hooks::engine`. IL injection points checked with `out/plugins29/il.sh` (the
  plugins25 il.sh dropped `ret` instructions: every later index was off).
- CanCombineDroppedItem exercised: the plugins server test (`tests/plugins/guards.rs`) drops two
  wood stacks, calls `merge::on_dropped_on`, and a sim step runs their contact merge; the hook
  sees both proxies' items (`wood 5+wood 3`) both ways.
- BlueprintShare OnItemAction NRE (new in this pass's first soak: a bot studied a blueprint):
  mirror items had no instanceData, so `blueprintTargetDef` was null. `ItemInfo` carries
  `instanceData.blueprintTarget/dataInt` both ways (view.rs, ContainerSync.Make/Current,
  writes.rs `apply_set`); test `guards::blueprint_target`.
- Audit (`out/plugins29/audit.sh`): subscribed and fired 189 → 193 of 352; unfired
  subscriptions 274 → 268.
- Not done (no port / no proxy): OnRecyclerToggle, OnCardSwipe, OnSurveyGather (charge killed
  before its drops), OnTurretToggle (rsf-io), OnEntityReskin (reskin not ported),
  OnCorpsePopulate (loot fills before the corpse exists; reordering moves net ids).

## Results

Top-500 load (ok / loaded of 498 / crash):

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins28 final (`out/plugins28/final`) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins29 final2 (1bb47014, `out/plugins29/final2`) | 373 | 390 | 17 | 10 | 98 | 0 |

- 78-plugin soak (port 29730), frozen 1bb47014: 4 errors (StackSizeController Unload NRE + 3
  missing-partner warnings, = baseline), 0 stand-in hits. The first soak (fe2f405a, before ABI
  17) had 5: the BlueprintShare NRE above.

## Next

- Unfired, most-used: OnNpcTarget (no AI), OnEntityEnter (trigger component as `this`),
  OnWeaponFired (no ProcessCLProject port), OnEntitySaved, OnMapMarkerAdded (no port),
  CanNetworkTo, item methods without a world (CanWearItem, OnItemSplit, OnLoseCondition,
  CanStackItem, OnMaxStackable), OnSamSiteTarget (no port), OnPlayerTick (PlayerTick proto).
- Central dispatch orders guards by surface.json; generated code can differ (Cannon
  RequestLightFuse: IsVisible before MaxDistance in the decompile, surface lists MaxDistance
  first). Only the hook order is affected.
- Older notes: `git show 0111c222:research/plugins-handover.md`.

## Tools

- `out/plugins29/build.sh`, `test.sh [quick]`, `verify.sh <tag> <host> <bindir>`, `soak.sh`,
  `one.sh <Name> [host] [bindir]`, `audit.sh`, `il.sh Type::Method [from] [to]` (locals `lN`,
  instruction indices = opj InjectionIndex); `out/plugins28/opj.py <Hook>...`.
