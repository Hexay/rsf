# car-sim handover (fix-car-sim19)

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
- fix-car-sim19 (A/B vs car-sim18: default and physx 263/263 same):
  - Truth vehiclebodies.json (helis, bikes, horses; research/vehicles/vehicle-bodies.md); staged
    out/truth-stage/car-sim/vb1, not installed yet (loader tolerates its absence).
  - Rides (physx/rides.rs): the attack heli as a dynamic actor behind `+rsf.physx.rides 1`, default off.
  - Fixed: `Cells::compound` handed out shapes pointing into dropped parts (use-after-free; it made hulls
    "uncookable" and bodies fall). `rsf_physx::Shape<'a>` now makes that a compile error (`Shape::mesh`).

## Next (approved order)
- Bikes on the car pipeline (`Bike` = `CarPhysics<Bike>`): needs a live `Body` + wheel rigs from
  vehiclebodies.json in place of carbodies.json.
- Tyre-shader lift (2.5–3 d; stop and tell main if the find step passes 1 day with no anchor), then scrap heli and minicopter,
  then the horse. Then a det scenario with a parked heli and a flown one (det runs physx; add rides on that entry only).

## Open
- Default mode still runs the boot catch-up (TODO(exact) in `step_fixed`). Switching it (defab18 run,
  out/car-sim/defab18): EntityPosition stamps change in 156 entries (car2-damage's now equal vanilla's
  411.6875), hurt-fire-s33 probes≠ 644→660. Needs the stamp source checked against vanilla's Time.time
  (re-phasing the step grid moves many entries) before switching.
- combat4-climate-s38 physx: what's left beyond default mode is player_corpse ragdolls (fix-thrown) and
  generic_world 45119; cars 11930/11967 (awake in vanilla's save) settle 1–5 mm.
- Active vehicle-constraint steps ≤ 512 ulp (wheelcollider.md § Open).
- Rides: contact outcomes diverge (deaths2-carrepel-s31 heli 36624: vanilla yaw 28°→8.5° then asleep, ours
  46° awake; 86→253 differ with rides on). No VehicleFixedUpdate forces, Reserved7 from actor sleep,
  children riding the actor; cells hold only dropped-row statics (TODO(exact) in rides.rs). Don't chase
  wall-clock contact outcomes (tripwires): prove contact on a det scenario against vanilla. Give the scene
  vanilla's actor set and creation order, never forced ids/pair order (docs/physics/PHYSICS.md); check contacts
  before the solver (DropOracle `--contacts`, research/thrown-handover.md).
- Car actor damping/sleep/iterations are constants: read components.json's Rigidbody record.
- `CarEnv::is_kinematic` answers false; kinematicWhileAsleep is false on every modular car (truth), true on one
  other CarSettings user.
- `BiomeVisuals` EnvironmentVolumeOverrides (TODO(exact) in biome_visuals.rs).
- Backlog: sack-through-terrain PhysX repro (PHYSX.md § Open), itemact-throw-s31 uid shift.

## Runs
- Physx single entry: `RSF_REGRESS_SERVER="+rsf.physx 1" target/sim/replay regress run <entry> --fresh` after
  `cargo build --profile sim -p replay --features rsf-server/physx` (via tools/locked.sh build).
- A/B sides: `REPLAY_AT_FEATURES=rsf-server/physx tools/replay-at.sh <sha>` for physx mode.
- `physx-car-add uid … asleep …` lines in server.log name each car's join state (`physx-ride-add` for rides;
  run with `RSF_REGRESS_SERVER="+rsf.physx 1 +rsf.physx.rides 1"` and `RSF_VEHICLEBODIES_JSON=<staged>`).
- Captures/oracles: history.sh under `tools/locked.sh vanilla` (rust-builds/26139947-car-sim clone, port 29560).
