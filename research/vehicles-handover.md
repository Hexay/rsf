# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles6` (from fix-vehicles5 + origin/master), worktree /srv/agents/work/rf-veh6.
Status and design: docs/server/VEHICLES.md § Engines and fuel, § World check. Method list:
`task rsre -- packet vehicles` (out/packets/26139947/vehicles.md).

## Done

- crates/rsf-vehicle: fuel system, engine state machine, ModularCar/Bike/Snowmobile input and
  requirements, car getters, VehicleModuleEngine perf/fuel, `EngineStorage.RefreshLoadoutData`,
  minicopter/scrap heli (`heli.rs`), rowboat/RHIB/balloon (`boat.rs`: fixed update, SetFlags,
  EngineToggle, BoatAI's heartbeat + StartEngine). `task vectors` passes.
- Server (`vehicle/engine/`): the above; boats under lockstep only (see VEHICLES.md); fuel
  use-up deferred to the heartbeat's DoRemoves (`item::removes` `Removal::Fuel`); heli
  `lastEngineOnTime` from UpdateNetwork's flag change; `rsf.collide` scenario pin.
- World check harness (tests/event_world.rs `run_scenario`, tests/vehicle_world.rs): lockstep
  restore (balloon), `start::start_invokes` (vehicles only: puzzle-reset RHIBs), heartbeat on whole
  start seconds, collision pins from rand.jsonl `car_damage`. Score 1353 → **9831/21735**
  (default capture); 12936/24840 on out/veh6/cap3 (has the `rb` tag; delete when done).
- `RSF_REGRESS_TRUTH=<dir>`: regress on a staged truth (tools/replay regress/run.rs).

## What diverges

- em2 health from f64 (vanilla 91.75, ours 101.03 after the pinned f46 hits; ours started at
  113.85): start health draws match vanilla's census (draws 2 and 4 of each record; draw 3 is the
  nested DecayEntity). Probe `BaseCombatEntity.Hurt` / `ModularCar.ModuleHurt` on em2 at f46 next.
  c2 engine fractions (from f501) follow from it.
- h1 flags: wheel grounded bits (physics). s1 `Reserved8`, c1 `Reserved7` f1704: physics.
- f96: FinishStartingEngine lands before the dump (vanilla: after). Moving `scenario::frame`
  ahead of `run_invokes` dropped the score to 877 — the order is subtler (DoTick vs LateUpdate).
- Boats in replays: a loaded deep-sea RHIB drops `On` on its first step and a mid-window spawned
  boat gains `Reserved3`; vanilla's send nothing (inv5-beartrap-s31 #142, decay-vehicles-s20 #28,
  …). Port BoatAI's driving (gas/steer → R2/R3/R4) and check vanilla's spawned-boat clock first.

## Next (goals 2–3 of the brief)

1. Waterlogged truth: staged copy out/veh6/truth-wl/26139947 (shared truth + out/truth-veh2's
   components.json). `RSF_REGRESS_TRUTH=$PWD/out/veh6/truth-wl/26139947 task regress`; if nothing
   moves away from vanilla, keep out/truth/26139947/components.json as `.prev` and copy it in.
2. Boats/RHIB/sub (RPC_EngineToggle, BoatDecay/WaterVehicleDecay, CheckInvalidBoat, BaseSubmarine
   ~450 lines), trains/workcart (~500), decay + collision damage (Bike.DoCollisionDamage, heli
   DelayedImpactDamage ~350). A boat scenario needs `dy` to float, `weather.ocean_scale 0` and a
   dumpveh boat branch.

## Capture recipe

data/scenarios/vehicles.txt's header (`OUT=out/vectors/vehicles`, private clone + port,
`RSF_DET_INVOKES=0-3200`, ~5 min; delete probe.jsonl after). HasFuel order analysis:
`PROBES` with `EntityFuelSystem.HasFuel` watching `this.fuelStorageInstance.uid` and
`this.nextFuelCheckTime`; a draw's owner is the tank whose next check equals `f/32 + Range(1,2)`.
Gotchas: probe `like` does not copy `watch`; leaf probes `cap = 0`; ported fns must be `traced`.
