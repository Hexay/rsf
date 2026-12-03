# car-sim handover (fix-car-sim4)

Doc: research/vehicles/car-sim.md (§ d2 (b)–(e), § Next). This file: state for the next agent.

## Done
- Live `Car::body` (vehicle/car_body_live.rs): create at engine::server_init, attach on set_parent and
  attached_modules::added, AddMass; `live_body` + car_sync::failed (drop, not panic, on unported paths).
  Conditional off/on reach it through conditionals::set_actives → car_sync.
- Attach-time geometry bit-exact (§ d2 (c)): tests/car_attach.rs over out/car-sim/hist5.
- Detaches (§ d2 (e)): vehicle/car_body_detach.rs — killed hierarchy (RemoveMass, then oi order, a mass round each)
  and hurt-trigger toggles; tests/car_detach.rs over out/car-sim/hist7 exact on every non-mesh change.
- carbodies.json installed (f9138f332); convex fuel tank from truth convexhulls.json (§ d2 (e)): fuel-tank cars get a
  live body. hurt-crude Hurt vectors recaptured with the fixed tap (out/car-sim/vec2).

- Free-flight integration (§ d3): rigid/integrate.rs, bit-exact on car-fall (tests/car_fall.rs, out/car-sim/hist8);
  pure, unwired.

- PxVehicle spike (research/vehicles/wheelcollider.md): rsf-physx builds physxvehicle; cpp/vehicle.cpp +
  bin car-spike. Unity's live sim data dumped (CarWheelTap actor scan, out/car-sim/hist14): stock layout, mapping
  confirmed. Spike answer YES: with Unity's sim data and body2World/body2Actor at the update, stock PxVehicle is
  bit-exact (154/154, out/car-sim/hist16: `car-spike … --unity-inputs --b2w --b2a`).

- Suspension frame port exact (rsf-unity unity::wheel, tests/wheel.rs); sprung masses = stock compute (car-spike
  `--inputs-only`). Main's decision: link physxvehicle, car becomes an rsf-physx actor (rigid/integrate.rs = oracle).
- `car-spike --full` (hist17): exact without active vehicle constraints (85/172, landing included); sticky-tyre /
  susp-limit steps ≤ 512 ulp with bit-equal constraint data (research/vehicles/wheelcollider.md § Full step).

## Open
- Known residual: active vehicle-constraint steps ≤ 512 ulp (wheelcollider.md § Open). Check 1D batch formation,
  island constraint order, joint vs contact path before disassembling the 1D prep/solve.
- Wired (fix-car-sim7, physx off by default). Physx-on A/B (A′ a25a43cd8 vs C 86843d1e6, out/car-sim/pxab2;
  scratchpad pxcar.py/pxrest.py): 15 cars closer, 11 entries farther; itemphys s10/s40 items shift with cars.
  In order: (1) boot-scene state moving 7 no-car entries (ids3-spoil physx_trace A vs A′, out/car-sim/st);
  (2) estvel-tickdt's 2.14 m jump at add (`physx-car-add … body-vs-transform`); (3) carshove car–car contacts.
- Car actor damping/sleep/iterations are constants: read components.json's Rigidbody record (extend the
  `"Rigidbody"` arm of truth/components.rs; tell fix-noclip). IsGrounded in GetCOMMultiplier.
- Moved-child shape re-pose (a loaded camper's bbq hood), RefreshModulesExcept/UpdateMountFlags on removal.
- ModularCar.ModuleHurt / BaseVehicleModule.Hurt: not claimed until integration.

## Runs
- Capture: scratchpad car-sim/history.sh <dir> under `tools/locked.sh vanilla` (SYSTEMS=..., PX_INIT=1; clone
  rust-builds/26139947-car-sim, port 29560).
- Spike capture: `PX_VEL=1 PX_INIT=1 SYSTEMS=car-land` history.sh (RSF_TAP_CAR_PX_VEL: velocity/force hooks,
  wheel lines, vmem dumps). Run: `crates/rsf-physx/target/release/car-spike <carshapes.txt> <car> <actor>
  [--unity-inputs] [--verbose] [--full]` from the worktree root (build: cargo --manifest-path crates/rsf-physx).
- Oracles: scratchpad car-sim/attach.sh <tag> <hist>, detach.sh <tag> <hist> [systems] (REMOTE_SLOTS=0).
