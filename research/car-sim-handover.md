# car-sim handover (fix-car-sim27)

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

- fix-car-sim20, physx mode only (default mode byte-identical on the 23 bike entries):
  - Bikes (non-sidecar) on the car pipeline (vehicle/bike_px.rs): vehiclebodies.json body and wheels,
    CarPhysics with Bike's ICar (car_px_env.rs), ride head/tail around it, AwakeBikePhysicsTick PD stabilisers,
    FreezeRotationZ while asleep. Needs vehiclebodies.json installed (main installs it with this pin).
  - Physx A/B on the 23 bike entries (out/car-sim/bike20-px): 18 same, 2 better (sja2-flamepin differ 79→77,
    sja3-npcshots 27→26), 3 worse (ids3-spoil differ 31→37, sja2-firespread state≠ 358→384,
    life-seconds 500→508). A side det-twice-identical on those three.
  - Det entries (out/car-sim/bike20-det): prefix unchanged (0, boot), state≠ det-ai-short 2392→2391,
    det-gather-nodes 2414→2411.

- det-loop rows (fix-car-sim20):
  - `BaseMountable.FixedUpdateCycle` extra on frame 0 (det-ai-short): the fixed grid restarted at
    `ceil(now)` so the start frame ran a step; now `floor(now) + 1/16` (clocks/fixed.rs), and the tag sits on
    the step (engine/mod.rs `fixed_step`). Ours steps on det frames 2, 4, … like vanilla. Rebuild replay
    after merging master before calldiff: a pre-b4fc7e3fd binary keys det frames one off.
  - Boot EnforceLimits kills (det-q0-io-small, io-small-a on the m2 world): victims' saved children were
    not linked yet (populate.rs `enforce_limits` links them first), and the halloween entry portal →
    dungeon → exit portal chain (events/dungeon_destroy.rs). Boot kills 20 → 81 of 81; first kills at f128.

- Det rows, fix-car-sim22–26 (26 carries all; 22, 24, 25 superseded):
  - Orphan records (parent uid not in the save): a disk boot loads them as roots in their cell's group
    (`persist::load::unparented_orphans`; vanilla Load's SetParent(null) runs before parentEntity is set). A live
    snapshot (`SpawnPins::live_save`) keeps the dangling parent: the live server really held it.
    det-loot-vend boot spawns 8003 of 8003. The roundtrip identity reference does the same (statediff/roundtrip.rs).
  - Saved horses on a disk boot run ServerInit (Spawn before Load: SaveRestore.cs:261), then take their saved
    breed/stamina (engine/horse.rs). det-ai-short MovementsUpdate 0 → 304 of 308. A live snapshot's horse stays
    a record (its updates are pins; without that clans-roles-s18 differ 48 → 50).
  - `DetermineIfStationary` without a pin: the physx actor's IsSleeping && !AnyMounted (engine/env.rs).
    det-ai-short DoTerrainCheck 50 → 637 of 673; det runs ~1.2× slower (cars step until they sleep).
  - BoatAI.SpawnAllScientists is not a row: vanilla also draws 4 per boat; the crew gap is earlier RNG.
- det-loot-vend "1 in 5" boot flake (fix-car-sim27) was not nondeterminism. A rerun of `replay det run` into the
  same `--out` booted from the previous run's ours.end.sav, because `persist::startup_save` prefers `rsf.persist`.
  Evidence: the bad boot's map-entity base was 24744 (that end save's max uid 24743, store 21424), and its bike
  pose equals that save's. det run now deletes a stale ours.end.sav first. 10 fresh 1-frame boots on binS were
  identical. Regress slots were never affected (fresh dirs).

## Next (approved order)
- Pedal bikes (3 of det-ai-short's 19 woken vehicles at f10): no actor, so they keep the saved `Reserved7`.
- Post-wake creep: the first target for the det vehicle scenario. sja2-firespread pedalbike 11697 wakes at
  t≈91 and tracks vanilla within 0.2 mm / 0.001° while vanilla sends poses (to t=96; static would be 0.8°
  off), then ours keeps creeping and ends 0.1° off in yaw. Unknown whether sleep timing or settle; the
  10 s CarPhysics sleep is ported. Native PhysX: existing oracle, not stepdiff.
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
- Bikes (TODO(exact) in bike_px.rs): Motorbike_Sidecar (second Rigidbody + hinge) stays off the pipeline;
  the stab raycast ignores Unity's mask/trigger filter; the `None` constraint's inertia re-assign. Adding bike
  bodies moves nearby bodies' contact outcomes (ids3-spoil drops, life-seconds car 11785).
- Backlog: sack-through-terrain PhysX repro (PHYSX.md § Open), itemact-throw-s31 uid shift.

## Runs
- Physx single entry: `RSF_REGRESS_SERVER="+rsf.physx 1" target/sim/replay regress run <entry> --fresh` after
  `cargo build --profile sim -p replay --features rsf-server/physx` (via tools/locked.sh build).
- A/B sides: `REPLAY_AT_FEATURES=rsf-server/physx tools/replay-at.sh <sha>` for physx mode.
- `physx-car-add uid … asleep …` lines in server.log name each car's join state (`physx-ride-add` for rides;
  run with `RSF_REGRESS_SERVER="+rsf.physx 1 +rsf.physx.rides 1"` and `RSF_VEHICLEBODIES_JSON=<staged>`).
- Captures/oracles: history.sh under `tools/locked.sh vanilla` (rust-builds/26139947-car-sim clone, port 29560).
