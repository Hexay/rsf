# Oxide plugin host: handover (2026-11-13, fix-plugins16)

Branch `fix-plugins16` (fix-plugins15 056e6b8f + work below + origin/master; gate 4ec4e840:
166/166 regress, tests, clippy), worktree
`/srv/agents/work/rf-plugins5`.
ABI stays **12**. Stand-in changed (`Standin/Impl/Routed.cs`: ResourceDispenser routes): branch
stand-in `out/plugins16/standin`. RsfHost and the Oxide patches changed: the shared
`out/plugins/26139947` needs `task plugins:build` after the merge.
Branch host: `out/plugins16/host`; tests: `out/plugins16/t.sh`; gate with
`RSF_PLUGIN_HOST=…/out/plugins16/host tools/fixgate.sh`.
Truth: nothing new.

## Done on fix-plugins16

- Dependency compile loop (AbsolutGifts + ImageLibrary): `Compilation.AddDependency` re-added a
  dependency that had just failed to every new compilation of its dependent; with the dependent
  sorted first (AbsolutGifts < ImageLibrary) each failure re-`Load`ed the dependent, which
  recompiled (its batch assembly was stale) and re-added the dependency, forever, inside
  `OxideMod.LoadAllPlugins`' boot wait (so `PluginHost::start` never returned). UiPlus failed fast
  only because ImageLibrary sorts before it. Fix (patches + `dotnet/oxide/Oxide.CSharp`): a source
  with compile errors is final until its file changes (`FailedSourceAt`; `Compile` answers false
  at once, `AddDependency` skips it); errors from a missing required plugin read "Missing
  dependencies: X" (upstream's OnMessage rule); the boot wait is capped at 90 s wall time
  (`OxideMod.BootLoadTimeout`: Oxide's compile timeout runs on the engine clock, frozen at boot).
  Host test: `crates/rsf-plugins/tests/host.rs` (BrokenDep + two dependents).
- CanAcceptItem (`item::gate::Gate`, `plugins::item_hooks::settle_accept`): MoveItem within the
  player and loot → player run the move on a copy until every question is answered, then for
  real; player → box asks once. Test: `tests/plugins/items.rs` (belt slot 4 refused).
- Harmony gates ResourceDispenser.GiveResourceFromItem / AssignFinishBonus; a gate's prefix-edited
  slots now come back to the caller (`sites::take_gated`). Test: `tests/plugins/harmony.rs`
  `dispenser_gates`.

## Top-200 (fix-plugins16 run: 158 load / 151 ok, compile 37, failed 5, crash 0)

Before (fix-plugins15): 158 / 151, compile 36, failed 5, crash 1. AbsolutGifts now fails in 4.5 s
with "requires missing dependencies: ImageLibrary" (was a 120 s timeout). Failure clusters are
unchanged: see `git show 056e6b8f:research/plugins-handover.md` § Top-200 failures.

## Not done / next

- Harmony routes: Chat.sayImpl / Broadcast (Route has two strings; Broadcast needs three),
  BasePlayer.PlayerInit (stash conn + identity for the original), SaveRestore.Load /
  DoAutomatedSave. Pattern: `sites!` entry, `Sites` const + stand-in body (`Routed.cs`),
  `Routing.Invoke`/`Original` cases, `plugins/route.rs` entry + `original` arm, the port's call.
- CanAcceptItem at ovens (`base::storage::deposit`), gives, racks, lockers, swaps out of loot.
- OnItemUse at container UseItem sites (turret ammo, quarry/coop, vehicle fuel, craft).
- Engine gaps: bone children don't follow a moving parent; containers mirrored for
  StorageContainer only; `LootContainer.PopulateLoot`/`SpawnLoot` throw; OnItemAdded/Removed
  fire after the step and only for player and loot containers.
- OWN_REPAIR types' own DoRepair/BuildCost; doors can't be `rsf.spawn`ed alone (need a doorway).
- PlayerGrid staleness after a teleport: `git show a154f436:research/plugins-handover.md`.

## Tools

- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`
  (Oxide's log: `/tmp/rsf-plugin-load-<pid>/logs`).
- Top 200: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load --host
  out/plugins16/host --plugins out/modscan/src/oxide-top200 --out out/plugins16/load200`.
- A hook's vanilla point: Rust.opj (`out/oxide-src/Oxide.Rust/resources/Rust.opj`,
  InjectionIndex = IL instruction index; ArgumentBehavior 3 = all incl. `this`, 2 = params) and
  `task rsre -- show 26139947 "Type::Method" --il`.
- botfarm repro in a worktree needs `target/sim/libsteam_api.so` (copy it from the cargo build
  dir's `steamworks-sys-*/out`).
