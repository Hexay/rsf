# car-sim handover (fix-car-sim2)

Doc: research/vehicles/car-sim.md (§ d2 (b)–(d), § Next). This file: state for the next agent.

## Done
- Live `Car::body` (vehicle/car_body_live.rs): create at engine::server_init, attach on set_parent and
  attached_modules::added, AddMass; `live_body` + car_sync::failed (drop, not panic, on unported paths).
  Conditional off/on already reach it through conditionals::set_actives → car_sync.
- Attach-time geometry bit-exact (car-sim.md § d2 (c)): tests/car_attach.rs over out/car-sim/hist5 (CarShapesTap
  history with tf/owner/oi/ochain). Capsule rotation: shape_pose::capsule_local_rotation.
- Truth: tools/truth CarBodyDump (modularcar + seats + *.campermodule). Regenerated
  out/truth-stage/fix-car-sim/run2/carbodies.json (2481073 bytes); NOT installed.

## Open
- VehicleFixedUpdate unwired (hurt-trigger toggles, carPhysics integration, IsGrounded): rsf_vehicle car_tick.
- Module removal: ModuleEntityRemoved / RemoveMass and detach order uncaptured (no removal in hurt scenarios).
- Convex mesh hull (2module_fuel_tank), child order (net id vs parenting order).
- ModularCar.ModuleHurt / BaseVehicleModule.Hurt: not claimed until the above.

## Runs
- Capture: scratchpad car-sim/history.sh <dir> under `tools/locked.sh vanilla` (clone
  rust-builds/26139947-car-sim, port 29560; one job per clone at a time: VANILLA_SLOTS=2).
- Oracle: scratchpad car-sim/attach.sh <tag> <hist dir> (REMOTE_SLOTS=0, RSF_CARBODIES_JSON staged).
