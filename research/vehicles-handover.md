# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles7` (fix-vehicles6 + origin/master), worktree /srv/agents/work/rf-veh7.
Status and design: docs/server/VEHICLES.md § Engines and fuel, § World check, § Collision damage,
§ Car and balloon decay. Method list: `task rsre -- packet vehicles`.

## Done (fix-vehicles7)

- World check 9831 → **15593/21735** (`task vehicles:world`). Causes: spawned car modules took
  the template child's saved health (the truth run's roll), now `SetUpModule`
  (`modular_car::set_up_module`); `rsf.hit` on a module ran generic Hurt, now the module chain
  (`car_damage::on_attacked`: ModuleHurt, propagation, OnModuleDamaged; a module never dies);
  `GetPerformanceFraction` rounds its ternary to float before the double sum. Found by probing
  `InitializeHealth` / `Item.set_condition` / `ModuleHurt` (recipe below).
- Decay on recorded `IsOutside` runs: `Bike.BikeDecay`, `PlayerHelicopter.DecayTick`,
  `BaseBoat.WaterVehicleDecay` (clocks/decay.rs). `Bike.DoCollisionDamage` riders
  (car_damage.rs). Regress: 14 entries with fewer state diffs (3 before).

## Open

- Boats outside lockstep (goal 2): lifting the gate in `engine::server_init` (with
  `vanilla_time_zero` already in place) still costs 5 entries +1 differ each, an extra
  `update(target)` after an RPC on a boat (VEHICLES.md § Engines and fuel lists them). Next: probe
  `MotorRowboat.SetFlags` / `EngineOnEligible` / `DriverInput` in sja3-npcshots-s25 #47 (a mount)
  via botfarm repro, then decide. BoatAI driving itself (context steering, raycast avoidance,
  2153 lines) is only observable as `Reserved2/3/4/12` and needs physics poses; vanilla's AI ticks
  only within 750 m of a connection (`HasCloseConnections`) or with a pursuit, so far deep-sea
  RHIBs get no heartbeat in vanilla either.
- World check left: heli wheel flags + `SetDefaultInputState` roll/pitch (`IsGrounded`), c1 f96
  FinishStartingEngine order, `Reserved7`/`Reserved8` physics flags.
- Goal 3 not started: BaseSubmarine (~450 lines), trains/workcart (~500), heli
  `DelayedImpactDamage` (needs a ClockTap record of `pendingImpactDamage`), a boat world-check
  scenario (`dy` to float, `weather.ocean_scale 0`, a dumpveh boat branch), `CheckInvalidBoat`.

## Probe recipe (short det capture, own clone)

`RSF_SCENARIO=$PWD/data/scenarios/vehicles.txt FRAMES=100 OUT=out/veh7/probe1 PORT=29740
SERVER_DIR=…/26139947-<area> TAP_BIN=out/tap-bin/veh PROBES=<toml> RSF_DET_RANDLOG=1
RSF_DET_INVOKES=0-100 tools/locked.sh vanilla sh tools/determinism-run.sh` (~3 min). Gotchas: a
short run's server.log is cut (Unity buffers it), use probe.jsonl; `RSF_SCENARIO` is required
(vectors-run.sh sets it, determinism-run.sh does not). Probe `like` does not copy `watch`; leaf
probes `cap = 0`; ported fns must be `traced`.
