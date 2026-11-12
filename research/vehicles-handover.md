# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles5` (`fix-vehicles2` was taken by an old merged branch), worktree
/srv/agents/work/rf-veh2. Status and design: docs/server/VEHICLES.md § Engines and fuel, § World
check. Method list: `task rsre -- packet vehicles` (out/packets/26139947/vehicles.md).

## Done

- crates/rsf-vehicle: fuel system, engine state machine, ModularCar/Bike/Snowmobile input and
  requirements, car getters, VehicleModuleEngine perf/fuel, `EngineStorage.RefreshLoadoutData`,
  minicopter/scrap heli (`heli.rs`). Vectors (data/vectors, `task vectors`): 228 pass, 0 fail,
  29 skip (boats/balloon fuel owners not ported; `AddFuel`; 11 heli fixed updates whose nested
  `IsGrounded` was not recorded while the body moved).
- Server (`vehicle/engine/`): bikes, snowmobiles, modular cars (modules, engine storages, central
  locking flag, car health = chassis item), minicopter/scrap heli; live inputs in `UpdateClients`;
  mount flags on the car, not the module; a bot's dismount now clears them (`dismount.rs`).
- World check `task vehicles:world` (tests/vehicle_world.rs). Score on the final capture
  (out/vectors/vehicles, the test's default): **1353/21735 lines identical** over 3105 dumps.
  It started at 34/18630 (car health 1, mount flags on the module, the model's clock one frame
  ahead of vanilla's `Time.time`: `determinism::start::time` fixed most of it).
- Truth `Waterlogged` point (tools/truth VehicleDump.cs): private run in out/truth-veh2/26139947
  (components only). Diff vs shared out/truth: 51 prefabs differ, every one only by the added
  `Waterlogged` entry. **Not installed**: needs a full regress with it first (point the server's
  truth at it, `task regress`), then copy components.json over out/truth/26139947.

## What diverges (per tag.field, lines; `RSF_VEH_SHOW=100000` prints them all)

- c1 engines/pendingFuel from f286: the car hits something while mouse-steering (FIRE_THIRD
  240–303) and vanilla wears its engine parts (collision → `OnModuleDamaged`, physics). Pin
  collisions or keep c1 off the steering run.
- c2 engines from f501, em2 health all run: module start health differs (vanilla 91.75, ours
  113.85). Vanilla's census has 4 draws per `ModularCar.SpawnPreassignedModules` record for a
  2-module car; ours makes 3 (pick + 2 healths). Find the 4th draw (vehicle/modular_car.rs:57–75).
- *.nextFuelCheckTime: HasFuel's `Random.Range(1,2)` comes from one site stream shared by all
  vehicles; ours consumes it in a different vehicle order within a frame. Check the order of
  `fixed_update` (descending net id) vs vanilla's `AllMountables` and PlayerServerInput order.
- s1 flags (`Reserved8` slow mode: terrain drag), `Reserved7` stationary, b2 health (landing
  damage): physics. h1 flags: wheel grounded bits flicker in vanilla while it settles/after it
  sleeps (ours pins them on for helis we spawn; save-loaded ones, `creation_frame == 0`, keep
  their saved bits — pinning those moved 30 regress entries, vanilla's resting contacts there are
  R1 only or none while asleep; `vehicle/update.rs`). h1 `lastEngineOnTime` 2.125 vs 2.0: vanilla's first flag change is
  its first `UpdateNetwork` (f68) after spawn.
- f96 one-line flag/throttle diffs: our `FinishStartingEngine` invoke fires before the frame's
  scenario dump, vanilla's after.

## Capture recipe

Command in data/scenarios/vehicles.txt's header with `OUT=out/vectors/vehicles
VEC_OUT=<dir> SERVER_DIR=<private clone> PORT=29540 TAP_BIN=out/tap-bin/veh2 RSF_DET_INVOKES=0-3200`
(~5 min; delete probe.jsonl, ~400 MB). Gotchas: probe `like` does not copy `watch`; leaf probes
must be `cap = 0`; a ported fn must be `traced` or its callees land at the wrong depth (the
vector compares depth-1 calls); the minicopter's passenger seat is ahead of the pilot's
(spawn pl6 behind-left: -9.5 -40.4).

## Next, by value/effort

1. The 4th SpawnPreassignedModules draw (fixes c2/em2 health and perf).
2. HasFuel draw order across vehicles.
3. Install the Waterlogged truth after a regress shows nothing moves.
4. AttackHelicopter (weapons, gunner input), heli DecayTick/collision damage, boats/sub, trains,
   Bike/Snowmobile decay — vectors each (recon notes for helis: this file's git history).
