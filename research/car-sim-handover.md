# car-sim handover (fix-car-sim3)

Doc: research/vehicles/car-sim.md (§ d2 (b)–(e), § Next). This file: state for the next agent.

## Done
- Live `Car::body` (vehicle/car_body_live.rs): create at engine::server_init, attach on set_parent and
  attached_modules::added, AddMass; `live_body` + car_sync::failed (drop, not panic, on unported paths).
  Conditional off/on reach it through conditionals::set_actives → car_sync.
- Attach-time geometry bit-exact (§ d2 (c)): tests/car_attach.rs over out/car-sim/hist5.
- Detaches (§ d2 (e)): vehicle/car_body_detach.rs — killed hierarchy (RemoveMass, then oi order, a mass round each)
  and hurt-trigger toggles; tests/car_detach.rs over out/car-sim/hist7 exact on every non-mesh change.
- carbodies.json installed (f9138f332).

## Open
- Integration (CarPhysics FixedUpdate → pose), IsGrounded (WheelCollider) in GetCOMMultiplier.
- Convex hull (2module_fuel_tank): wait for fix-truth-extract's tap fix; crude-car Hurt vectors' convex words are
  hull polygons, not vertices.
- Moved-child shape re-pose (a loaded camper's bbq hood), RefreshModulesExcept/UpdateMountFlags on removal.
- ModularCar.ModuleHurt / BaseVehicleModule.Hurt: not claimed until integration.

## Runs
- Capture: scratchpad car-sim/history.sh <dir> under `tools/locked.sh vanilla` (SYSTEMS=..., PX_INIT=1; clone
  rust-builds/26139947-car-sim, port 29560).
- Oracles: scratchpad car-sim/attach.sh <tag> <hist>, detach.sh <tag> <hist> [systems] (REMOTE_SLOTS=0).
