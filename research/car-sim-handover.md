# car-sim handover (fix-car-sim18)

Doc: research/vehicles/car-sim.md, research/vehicles/wheelcollider.md, docs/server/PHYSX.md (§ Not done).
This file: state for the next agent.

## Done
- Live `Car::body` (vehicle/car_body_live.rs), attach/detach geometry bit-exact (tests/car_attach.rs,
  tests/car_detach.rs), free-flight oracle (rigid/integrate.rs, tests/car_fall.rs).
- PhysX car: rsf-physx actor + PxVehicleNoDrive (item_physics/physx/cars.rs), CarPhysics port
  (rsf-vehicle car_physics_update.rs) driven by vehicle/car_px.rs; stock PxVehicle bit-exact on Unity's inputs
  (wheelcollider.md § Full step).
- Map statics in creation order incl. `BiomeVisuals` variants (fix-car-sim16/17): `.biom` sidecar
  (rsf-physics library/biome_visuals.rs, codec_biome.rs; installed out/physics/26139947/colliders5.biom).
- fix-car-sim18, physx mode only:
  - A replay's boot no longer runs 50 catch-up physics steps (item_physics/mod.rs `step_fixed`): physics
    starts on the fixed grid. The catch-up let parked cars roll free before their first FixedUpdate.
  - Cars join the scene before their FixedUpdate (physx/mod.rs `cars_before_fixed_update`, engine `fixed_step`).
  - A live save's car with `Reserved7` joins asleep (cars.rs `saved_asleep`); a rebuilt actor keeps its sleep.
  - Full physx A/B (A 5cf938740, B e789c77ab, out/car-sim/pxab18): 251 entries better, 0 worse,
    state≠ −21035, 67 FAIL→PASS; the modular-car EntityPosition sendcounts (combat4-climate-s38,
    gather-herdjoin-r2, loot-countdown) are gone.

## Open
- Default mode still runs the boot catch-up (TODO(exact) in `step_fixed`). Switching it (defab18 run,
  out/car-sim/defab18): EntityPosition stamps change in 156 entries (car2-damage's now equal vanilla's
  411.6875), hurt-fire-s33 probes≠ 644→660. Needs the stamp source checked against vanilla's Time.time
  (docs/net/replay-timing notes: re-phasing moves many entries) before switching.
- combat4-climate-s38 physx: what's left beyond default mode is player_corpse ragdolls (fix-thrown) and
  generic_world 45119; cars 11930/11967 (awake in vanilla's save) settle 1–5 mm.
- Active vehicle-constraint steps ≤ 512 ulp (wheelcollider.md § Open).
- Car actor damping/sleep/iterations are constants: read components.json's Rigidbody record.
- `CarEnv::is_kinematic` answers false; kinematicWhileAsleep is false on every modular car (truth), true on one
  other CarSettings user.
- `BiomeVisuals` EnvironmentVolumeOverrides (TODO(exact) in biome_visuals.rs).
- Backlog: sack-through-terrain PhysX repro (PHYSX.md § Open), itemact-throw-s31 uid shift.

## Runs
- Physx single entry: `RSF_REGRESS_SERVER="+rsf.physx 1" target/sim/replay regress run <entry> --fresh` after
  `cargo build --profile sim -p replay --features rsf-server/physx` (via tools/locked.sh build).
- A/B sides: `REPLAY_AT_FEATURES=rsf-server/physx tools/replay-at.sh <sha>` for physx mode.
- `physx-car-add uid … asleep …` lines in server.log name each car's join state.
- Captures/oracles: history.sh under `tools/locked.sh vanilla` (rust-builds/26139947-car-sim clone, port 29560).
