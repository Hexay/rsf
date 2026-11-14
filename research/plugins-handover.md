# Oxide plugin host: handover (2026-11-14, fix-plugins17)

Branch `fix-plugins17` (origin/fix-plugins16 + work below + origin/master 8e3aa18e), worktree
`/srv/agents/work/rf-plugins5`.
ABI **13** (RouteAbi gains a third string, `s: [Str; 3]`). Stand-in changed (`Standin/Impl`:
Routed.cs, Calls.cs, Containers.cs) and RsfHost changed: the shared `out/plugins/26139947` needs
`task plugins:build` after the merge (a host of ABI 12 refuses to boot).
Branch host: `out/plugins17/host`; tests: `out/plugins17/t.sh`; gate with
`RSF_PLUGIN_HOST=…/out/plugins17/host tools/fixgate.sh`.
Truth: nothing new. Vectors: 8 new DoRepair vectors (`data/scenarios/repair_own.txt`).

## Done on fix-plugins17

- Harmony routes (PLUGINS-HARMONY.md): Chat.sayImpl (Gate), Chat.Broadcast (Call),
  BasePlayer.PlayerInit (Gate, the name rides in `s[0]`), SaveRestore.DoAutomatedSave (Gate; every
  save, `server.save` and shutdown go through `persist::do_automated_save`), SaveRestore.Load
  (Query, replayed at boot with `Persist.loaded`). Hook-firing bodies are gates: hooks inside a
  managed call are skipped, so the body runs after it (postfixes run before the body).
  Test: `tests/plugins/routes.rs`.
- LootContainer.SpawnLoot / PopulateLoot are plugin calls that run at once (`loot::fill::populate_loot`);
  the proxy re-reads the filled inventory in the call. Test: `tests/plugins/loot.rs`.
- Container mirror covers ContainerIOEntity and DroppedItemContainer (`ContainerSync` keyed by
  entity); OnItemAdded/Removed fire after each client message (`plugins::after_message`) as well
  as after the step, and for those containers too.
- Bone children follow a moving parent (`children::parenting::BonePose`, `entity::bounds::level`).
- CanAcceptItem at oven deposits, gives (`item::give::give_gated` dry run), racks, lockers and
  swaps out of loot (`item_hooks::accepts_into`).
- Per-type repair (`combat::repair_own`): ShouldRepairViaParent / BallistaGun / balloon equipment
  redirects, PlayerHelicopter's engine-on refusal, BatteringRamHead cooldown 0, PlayerBoat cost
  fraction 1, HotAirBalloon's equipment BuildCost, TrainCar revive. Bug fixed: BuildCost read only
  craftable blueprints; uncraftable repair items (minicopter, ram head, balloon) are in
  `itemBlueprints`. `tests/repair_vanilla.rs` (ignored) matches all 30 vectors bit for bit.
  The engine-on refusal has no vector: an idle minicopter clears `On` before the next frame.

## Top-200 (fix-plugins17 run: 158 load / 151 ok, compile 37, failed 5, crash 0)

Same as fix-plugins16; every compile failure is still a member 26139947 lacks.

## Not done / next

- OnItemUse at container UseItem sites (turret ammo, quarry/coop, vehicle fuel, craft).
- ConstructableEntity's build-progress DoRepair (skipped); TrainCar's ActualDeath re-invoke.
- Doors can't be `rsf.spawn`ed alone (need a doorway).
- PlayerGrid staleness after a teleport: `git show a154f436:research/plugins-handover.md`.
- Top-200 failure clusters: `git show 056e6b8f:research/plugins-handover.md` § Top-200 failures.

## Tools

- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`
  (Oxide's log: `/tmp/rsf-plugin-load-<pid>/logs`).
- Top 200: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load --host
  out/plugins17/host --plugins out/modscan/src/oxide-top200 --out out/plugins17/load200`.
- A hook's vanilla point: Rust.opj (`out/oxide-src/Oxide.Rust/resources/Rust.opj`,
  InjectionIndex = IL instruction index; ArgumentBehavior 3 = all incl. `this`, 2 = params) and
  `task rsre -- show 26139947 "Type::Method" --il`.
- Repair vectors: `SYSTEM=repair_own PROBES=data/vector-probes/repair.toml FRAMES=1500
  tools/locked.sh vanilla sh tools/vectors-run.sh` (own `PORT`/`SERVER_DIR` when another session
  holds the other vanilla slot); scenario `rsf.call` can't reach `SetFlag` (use `rsf.set <tag> flags`).
- botfarm repro in a worktree needs `target/sim/libsteam_api.so` (copy it from the cargo build
  dir's `steamworks-sys-*/out`).
