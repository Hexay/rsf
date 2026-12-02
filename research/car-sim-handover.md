# car-sim handover (fix-car-sim)

Doc: research/vehicles/car-sim.md (§ d2 (b)–(d), § Next). This file: state for the next agent.

## Done (this push)
- Live `Car::body`: crates/rsf-server/src/vehicle/car_body_live.rs. `create` at engine::server_init (ModularCar),
  `attach` from children/parenting.rs set_parent and vehicle/attached_modules.rs added, `change_mass` = AddMass.
  `Car::live_body` marks it; car_sync::failed drops a live body on an unported path (vectors still panic).
- Truth: tools/truth/src/CarBodyDump.cs → carbodies.json, staged out/truth-stage/fix-car-sim/carbodies.json
  (66 prefabs). NOT installed: until main installs it into out/truth/26139947/, `ModuleData::bodies` is empty and
  live bodies are never built (the change is inert).
- rsf-physics: rigid/attach.rs (shape/owner words, lossyScale geometry), rigid/unity_mass.rs (Unity mass and
  centerOfMass setters), body.rs `update_mass_distribution_com`, `unity_com`.
- rsf-vehicle vehicle_base.rs add_mass/remove_mass (pure); car.rs `total_mass`, `real_local_com`, `live_body`.
- Tap: tools/tap/src/CarShapesTap.cs `RSF_TAP_CAR_SHAPES_HISTORY=1` (init/parent/added/removed/load/refresh + gc).
  Captures: out/car-sim/hist/{hurt-crude,hurt-load}/carshapes.txt.

## Results
- Oracle (`cargo test --profile sim -p rsf-server --test car_body -- --ignored --nocapture`, RSF_CARBODIES_JSON):
  out/car-sim/carbody-live2.{log,jsonl}: flags all equal; pose/geom ulp diffs from attach-time vs vector-time pose.
- AddMass: chassis init com 3ea33334/bc03126f bit-exact vs capture; module steps need the live InverseTransformPoint.

## Open (TODO(exact) at car_body_live.rs head)
- Oracle at attach time: add the car transform to CarShapesTap init/parent lines, re-capture, compare.
- Integration (body2world), WheelCollider/IsGrounded, hurt/heat trigger toggles, detach + RemoveMass,
  convex hull for 2module_fuel_tank, child order (net id vs parenting order).
- ModularCar.ModuleHurt / BaseVehicleModule.Hurt: not claimable until the above.
