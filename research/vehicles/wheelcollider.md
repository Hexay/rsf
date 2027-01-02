# WheelCollider through PhysX's vehicle SDK (fix-car-sim spike, build 26139947)

Question: does stock PhysX 4.1.2's vehicle SDK (rsf-physx, built from source) reproduce Unity's WheelCollider
bit for bit, and what does Unity add on top? Notes on Unity's native code are descriptions, not code.

## Unity side (UnityPlayer.so, Linux dedicated server)

- Unity links the PhysX vehicle SDK statically from its "PhysX-Custom" fork (source paths in the binary's strings:
  PxVehicleNoDrive, PxVehicleWheels, PxVehicleTireFriction, …). Each Rigidbody with WheelColliders is one
  PxVehicleNoDrive (type byte 3), its wheels in blocks of four.
- WheelCollider icalls store their values in the native WheelCollider object (spring/damper/targetPosition at
  +0x90..+0x98; targetPosition is clamped to [0, 1]) and post a command through the physics dispatch
  (0x15c1f40: `(cmd & 0x3c000000) − 0x4000000 >> 26` picks a table; index 7, the vehicle table at 0x2333650,
  is filled at runtime: read with RSF_TRUTH_PEEK). ResetSprungMasses (0x1738b20) marks a dirty bit (slot 0x11)
  and recomputes through 0x1735830.
- The vehicle update runs once per simulate for every vehicle together, before the step, in velocity-change mode:
  it writes `setLinearVelocity`/`setAngularVelocity(…, wake=false)` from inside PhysX's post-update (return address
  0x1e16ea2), as stock `PxVehicleUpdate::updatePost` does.
- Codegen: no FMA/vfmadd in the vehicle code region (0x1e00000–0x1e30000); scalar SSE (mulss/addss), as our
  build (`-msse2 -mno-fma -ffp-contract=off`).

### Query filter

- The suspension raycasts go through a PxBatchQuery (createBatchQuery, scene vtable +0x270, at 0x15c41cd).
  Its preFilterShader is 0x15bd0c0: the vehicle manager's constructor 0x15c3850 gets it from 0x15bcc00 and
  stores it at +0xe8. There is no postFilter. Filter data offsets are bytes; hi16 is word2's upper half.
- Rule order. eNONE if the query and object word3 lo16 are equal and not 0xffff (the car's own shapes). eNONE
  if the object's hi16 has 0x4000. eNONE if either hi16 has 0x2000. Then the layer test (word0/word1 both ways,
  with override bit 0x1000 and the 7-bit rank at hi16 >> 5). Then the IgnoreCollision pair set (word3 hi16).
  Otherwise eBLOCK.
- Object 0x4000 is the trigger flag. The only other reader is ControllerContactFilter::preFilter (0x15c0c90,
  RTTI `PhysicsCommands::PhysX::ControllerContactFilter`), which drops 0x2000|0x4000, and CharacterControllers
  ignore triggers. The sim shader never reads it; it uses PxFilterObjectIsTrigger. Unity's other queries
  (e.g. BroadPhaseQueryFilterCallback 0x15b9090) test the shape's eTRIGGER_SHAPE flag against hitTriggers.
- So wheels never hit triggers, and `Physics.queriesHitTriggers` (1 in globalgamemanagers) is not consulted.
  Ours: query word2 ≠ 0 marks a trigger and `wheel_filter` skips it.
- Not found: the code that writes 0x4000. The trigger reading comes from these readers, not from a writer.

### Tyres

- Unity installs its own PxVehicleComputeTireForce, 0x15bd1e0 (set in 0x15bd4b0 and 0x15bcb90). Its shader data is the
  native WheelCollider's two friction curves as serialized, forward then sideways, five floats each: extremum slip and
  value, asymptote slip and value, stiffness. Camber, PhysX's tyre friction and the ground's material are ignored.
- Ours is cpp/tire.cpp. `physx_oracle`'s `tf` line calls Unity's; rsf-physx's test holds 1,000 answers, all bit-equal.
- The slips that feed it (0x1e0bbb8 on) read as stock computeTireSlips.
- A new vehicle gets setSubStepCount(5, 5, 1) and minLongSlipDenominator 4 (0x15bcb90). CarPhysics replaces the
  substeps by (1000, 1, 1); helicopters and the horse never call ConfigureVehicleSubsteps.
- With friction: minicopter, scrap helicopter, horse. CarPhysics' vehicles (cars, bikes, snowmobiles, siege weapons,
  crane) set stiffness 0.

## Rust side (CarPhysics)

- CarPhysics sets every WheelCollider's forward and sideways friction to stiffness 0 and calls
  ConfigureVehicleSubsteps(1000, 1, 1). The PhysX tyre model therefore contributes nothing: the WheelCollider
  is the suspension spring/damper and its ground raycast. Tyre forces are CarPhysics' own
  `AddForceAtPosition` calls (addForce + addTorque, eFORCE, before the step).

## Unity's live sim data (CarWheelTap actor scan, out/car-sim/hist14, bare 3-socket chassis)

PxVehicleNoDrive's allocation holds the vehicle, then its PxVehicleWheels4SimData (stock layout, 28 words after
`mActor`). Values for the car_chassis_3module WheelColliders (radius 0.35, mass 25, suspensionDistance 0.25,
spring 20500, damper 2500, targetPosition 0.25, center 0, forceAppPointDistance 0, wheelDampingRate 0.25):

| field | value |
|---|---|
| suspension | spring, damper as set; maxCompression = dist·(1−target) = 0.1875; maxDroop = dist·target = 0.0625; camber 0 |
| sprung mass | ResetSprungMasses' result (equals `WheelCollider.sprungMass`; 112.98, 113.02, 169.52, 169.48 here) |
| wheel | radius, width 0.1, mass, MOI = ½·m·r², damping = wheelDampingRate, maxBrakeTorque 1500, steer/toe 0 |
| tyre | PxVehicleTireData defaults |
| travel dir | (0, −1, 0) in the actor frame |
| centre offset | wheel at rest (center − up·dist·(1−target)) minus the centre of mass, actor frame |
| force app points | centre offset − up·radius (+ forceAppPointDistance) for both suspension and tyre |
| sim flags | 0; substeps (1000, 1, 1); minLongSlipDenominator 4; tyre load filter defaults |

## Results (`car-spike`, crates/rsf-physx/src/bin/car_spike/)

Each step puts a shapeless body at vanilla's actor pose, mass frame and velocities, runs suspension raycasts +
PxVehicleUpdates against the map's statics, and compares the velocities written with Unity's.

- **Bit-exact**: with Unity's sim data (`--unity-inputs`) and Unity's body frames at the update (`--b2w --b2a`),
  our raycasts and our own wheel state reproduce every vehicle update: 154/154 on the flat 0.5 m drop
  (out/car-sim/hist16, car 4665; data/scenarios/car-land.txt), with spring force and velocities bit-equal.
- The chassis frame is the gotcha: the vehicle reads PxsBodyCore body2World (+0x140) and body2Actor (+0xb0).
  Rebuilding them via setGlobalPose(getGlobalPose) + setCMassLocalPose rounds through each other: ~1 ulp of
  world-space y in the suspension line, 50–250 ulp of spring force. Carry the body as PhysX's internal frames.
- Ruled out on the way: PhysX version (UnityPlayer passes PX_PHYSICS_VERSION 0x04010200: 4.1.2), the query (Unity's
  own hit points injected changed nothing), wheel state (Unity's PxVehicleWheels4DynData seeded: prevJounce −maxDroop
  in air, as stock), codegen (scalar SSE, no FMA), the suspension-force block (same operation order as stock).
- A wheel's terrain hit depends on what the ray met before: `raycast_heightField` rounds by the ray's length, which each
  earlier hit shortens. So a tree in reach of the ray can move the hit by an ulp of the terrain frame's height (6e-5).
  The scene's own pruner tests in another order: `cars::terrain_hit` takes the terrain's hit from
  `PhysicsWorld::raycast_terrain_in_order` (vanilla's static tree).

- Suspension frame (rsf-unity `unity::wheel::suspension_frame`, native 0x1735c70): the wheel's world point
  (`TransformPoint(center)`) minus the rigidbody's world centre of mass (unscaled localToWorld), back through the
  transposed unscaled rotation, then `−up·dist·(1−target)`; distances scaled by the wheel's |lossyScale.y|. Computed at
  the pose and mass of the call, so it carries that pose's rounding. Exact on 5 cars × 2 captures (tests/wheel.rs).
- Sprung masses: ResetSprungMasses (0x1735830) collects every wheel's frame and hands the centres to stock
  PxVehicleComputeSprungMasses (centre of mass 0, gravity y; handler 0x15be010) with the actor's `getMass`, 1 / the
  stored inverse mass: an ulp off `Rigidbody.mass` on a 1020 kg car. One negative share makes every wheel's mass / n.
  A collider joining or leaving the Rigidbody runs it again, triggers included, at the car's pose then: it writes the
  sprung mass, centre and force points only; maxCompression, maxDroop and radius stay as the wheel's setters left them.
- Radius: |radius · lossyScale.y| (at least 1e-5), MOI ½·m·r·r of that radius (0x17375fc, 0x17376d8). A rotated car's
  lossy scale is up to 2 ulp off 1, so both differ between cars. Steer angle
  (0x1738020): clamped to ±360, 0 under 1e-5 or if NaN, then (deg/360 + deg/360)·π.
- Compare a car with vanilla per step: CarShapesTap (`RSF_TAP_CAR_PX_VEL=1`) against ours' `physx_trace` car lines
  (rsf-server physx/car_trace.rs).

## Full step (`car-spike --full`, out/car-sim/hist17)

CarPhysics' forces + vehicle update + simulate against the next dump, with Unity's frames written each step:
- Exact through the 0.5 m landing (steps 0–16) and on every step without an active vehicle constraint (85/172).
- Needed for that: Unity's solver iteration defaults (3 position, 1 velocity); a nonzero tyre-friction pair with a
  zero tyre-force shader (Unity's stiffness-0 friction curves: no tyre force, but PhysX's sticky-tyre timers and
  constraints run, which a zero pair friction skips); each step's motorTorque/brakeTorque/steerAngle (CarPhysics'
  1e-5 motor torque and 10000 handbrake decide "intention to accelerate"). Wheel state then matches word for word.
- Off by 1–512 ulp (≤ 2e-7) only on steps with an active sticky-tyre or suspension-limit constraint; the
  constraint data (dirs, offsets, targets, flags) is bit-equal to Unity's, so the gap is in the solver's 1D
  spring-constraint path.

## Wiring (`+rsf.physx 1`, feature `physx`)

- A live modular car (`Car::body` built, unparented) joins the PhysX scene as a dynamic actor from `Car::body`
  (simulated shapes on their colliders' layers, mass frame, raw b2w/b2a) with a PxVehicleNoDrive over its four
  WheelColliders (item_physics/physx/cars.rs, car_shapes.rs). Shape changes rebuild it, velocities kept.
- Per fixed step: ModularCar's `carPhysics.FixedUpdate` (rsf-vehicle car_physics*, car_tyres; server env
  vehicle/car_px*.rs) sets wheel torques, damping, sleep and AddForceAtPosition on the actor; then the scene's
  vehicle updates, simulate, and the pose back into the Transform and `Car::body`. GetSpeed reads the actor.
- WheelCollider settings come from carbodies.json's wheel entries (truthdata4 dump, equal to the hist17 `wp`
  values; a car without them stays out of the scene; the prefab's friction stiffness 1 is zeroed by CarPhysics' constructor). Not ported:
  WaterFactor, TriggerVehicleDrag, dragMod (0), a parented car (left static), the vehicle.disable_wheels_when_sleeping
  convar (its default, true), the statics' layer row (the dropped-item one).

## Solver vs UnityPlayer (2026-12-13, exact-solver-2)

hist17 car 4665, `--full --unity-inputs --b2w --b2a`: 85/172 steps velocity-exact (every miss has an active
vehicle constraint; vehicle updates 173/173 exact).
- **Batching, found**: PhysX batches 1D constraints 4-wide (setupSolverConstraint4 / solve1D4_Block) once ≥ 4 have
  rows; hist17 has 5 cars. `--copies 3` (3 shapeless twins of the car) takes that path: 115/172. Union with the
  scalar path: 123/172. Production needs nothing: our scene batches as vanilla's when it holds the same cars.
- **Not our build, proven**: tools/unity-native/uexec.c swaps car-spike's functions for UnityPlayer's own machine
  code; output stays bit-identical (copies 0 and 3) with Unity's setupSolverConstraint, preprocessRows,
  setupSolverConstraint4, solve1DBlock / Conclude / WriteBack, solve1D4_Block / Conclude / WriteBack,
  SolverCoreGeneral::solveV_Blocks, PxsPreIntegrateTask::runInternal, copyToSolverBodyData, integrateCore and
  PxVehicle's vehicleSuspLimitConstraintSolverPrep. Unity addresses (26139947): 1f1e410, 1f1cec0, 1f21250, 1f420e0 /
  1f42560 / 1f42a60, 1f49ae0 / 1f4a090 / 1f4a0e0, 1f45200, 1f31e80, 1f40e30, 1ee34d0, 1e19ff0 (found from the
  gVTableSolve* tables at 0x2248bb0/c00/c50 and op-sequence matching). Gotcha: Unity's per-TU aos `gMaskXYZ` is
  dynamically initialised (.bss); uexec runs those initialisers, without them the solver reads a zero mask.
- Ruled out as well: PxConstraint flags (eDISABLE_PREPROCESSING, eIMPROVED_SLERP, eDRIVE_LIMITS_ARE_FORCES),
  scene flags (only enhanced determinism matters: it cancels batching), friction type (`--friction`), threaded
  solve (`--threads`, 40 copies), iteration counts 4/6/8 × 1/2/4, stabilization, inertia ±1 ulp (the tap's `it`
  gives Unity's stored `inv` exactly), force-time body2World (equals the update's), seeded wheel state and hits.
- **Residual**: 49/172 steps match neither path, 1–512 ulp (most ≤ 64), mostly angular velocity, nearly all
  with CarPhysics forces; some have a single sticky row where both paths agree with each other but not with Unity.
  With Unity's own code giving our numbers, the difference is in the step's inputs or scene: something the capture
  doesn't record touches the car's solve (an extra constraint or contact on the body, its batch/island). Next:
  recapture car-land with the car's per-step `getNbConstraints`, contact pairs and the solver's inputs (a detour at
  setupSolverConstraint / PxsPreIntegrateTask in UnityPlayer dumping the PxSolverConstraintPrepDesc and
  PxSolverBodyData for the car), then diff ours row by row.
- **Found (exact-solver-3, car-land recapture carland-2)**: the missing input was body2World. `rsfpx_set_body2world`
  wrote NpRigidDynamic+0x140, which is Scb::Body's `mBufferedBody2World`, not the PxsBodyCore the solver reads;
  the core kept setGlobalPose's pose·body2Actor (1–2 ulp off in q and p). It now goes through
  Scb::Body::setBody2World (buffer and core). The server's save-loaded cars (item_physics/physx/cars.rs) used the
  same call. car-land (186 car steps, carland-2): copies 0 93 → 112, copies 3 121 → 171; union over copies 0–3
  184/185. Steps that miss on one path are batching (Unity's island holds 2–5 vehicle constraints per step; the
  dump's `hdr` strides say which). Left: step 80 (a 4-wide batch plus a scalar one, 1 ulp).
- Tools: tools/unity-native/solverdump.c (LD_PRELOAD or dlopen; wraps SolverCoreGeneral::solveV_Blocks /
  solveVParallelAndWriteBack via their vtable slots, dumps headers, descs, constraint words and the target car's
  PxSolverBody/PxSolverBodyData per solve); the tap arms it with `RSF_TAP_SOLVER_DUMP=<so>` (SolverDumpTap.cs,
  marks each car FixedUpdate). Ours: `RSFDUMP_AUTO=1 RSFDUMP_ALL=1 RSFDUMP_SOLVEV/P=<nm hex> LD_PRELOAD=… car-spike`.

## Solve order (2026-12-13, exact-ram-1, ram + door + D6 hinge, ramland-3)
- DyDynamics.cpp:1143 sorts an island's constraint descs by `Dy::Constraint::index`, descending (`ConstraintLess`);
  island edge order, wake-up and kinematic↔dynamic switches don't reach the solve order.
- The index comes from Sc's constraint ObjectIDTracker: a LIFO free list (Cm::IDPool `popBack`), and released ids
  only rejoin it at the end of a step (ScScene.cpp:3585). Freeing the top id shrinks the range instead.
- So a vehicle created from fresh ids solves its 4-wheel blocks last-first; one created after ≥ 2 ids were freed
  (and a step passed) solves them first-first. The ram on a live server gets recycled ids (Unity's ramland-3 order:
  joint, block 0, block 1, contact); server wiring must reproduce the scene's constraint create/free history.
- car-spike `SPIKE_RECYCLE=1` (rig.rs) frees a throwaway vehicle's ids first: 12 → 38/174 exact; steps 0–16 exact.
- Step 17 on, Unity solves the joint in a 4-wide 1D batch (len 171) with the sticky-tyre constraints of the three
  boot-spawned world cars (2572 2612 2596, 100+ m away: islands are merged for the solve, distance doesn't matter).
  car-spike `SPIKE_WORLD="id:actor …"` adds them (statics under each, steps from the ram's first frame): the batch
  matches Unity's and the ram and door stay exact although the cars' own values are far off (SIMD lanes are
  independent; car order within the batch doesn't matter, only that the joint batches 4-wide).
- Sleep gates the batch: CarPhysics.FixedUpdate calls `rBody.Sleep()` itself (stationary 10 s, no driver), seen as
  the next dump's `sleep 1`; without it our cars stay in the batch from step 145. Spike: putToSleep after the
  vehicle update of that step (before it, our vehicle update wakes the body again).
- Result (2026-12-13, RECYCLE + WORLD + sleep): 174/174 velocity-exact, 165/174 pose-exact: Unity's ram still moves
  in its Sleep() step (the vehicle's velocity write lands after Sleep), ours is zeroed; the 9 asleep steps after it
  carry that one offset. Controls: RECYCLE alone 46/174, WORLD alone 20/174.
- Server consequence: ids and batches are scene-global, so the ram is exact only if the whole scene's vehicle and
  joint create/free history (boot car spawns, module rebuilds in physx/cars.rs `sync`) and scripted sleeps match.
  Runner: out/exactness/solver/ramworld.sh <tag> [ENV=val] (WORLD= overrides the car list).
- Vanilla's ids, tapped (RSF_TAP_CONSTRAINT_IDS=1: `cids <event> frame <n> pool <current> <free> <pending> free <top
  first> cons <id>:<rid0>:<rid1>:<actor0>:<actor1>`, PxIds.Constraints; ours: `World::constraints`/`constraint_pool`).
  ramland-4: at boot 6 constraints (ids 1 2 3 on three other actors; cars 2572 = 5, 2596 = 7, 2612 = 9); 2572's
  camper attach frees 5 and takes 10. The ram's init takes 5 (door vehicle), then 8 6 (freed again), then 4 0 (ram
  blocks) from the free list and a fresh 11 (joint): solve order joint 11 > 10 > 9 > 7, as the spike needed.
- Per entity (tap cids.txt, ramland-6): every build happens in AwakeFromInstantiate (none at the raw instantiate or
  the entity-scene move). Boot-save load order: pedaltrike (0 freed, 1), two ridablehorses (2, 3; one 1-body
  constraint each), cars 2572 (4 freed, 5), 2596 (6, 7), 2612 (8, 9); then 2572's camper attach re-inserts its actor
  (RigidSim 12125 → 12606) and rebuilds 5 → 10. Ram activation: door 5, ram 8 6 freed then 4 0, joint 11.
  Vehicles with more than two wheels build again as they grow (§ Constraint ids). Frees: horses 2 3 (frame +132), cars
  on CarPhysics sleep (disable_wheels_when_sleeping), trike 1 later.
- A ConstraintSim (so its id) is also destroyed and re-made when an attached actor leaves and re-enters the scene
  (ScConstraintSim.cpp), so re-inserts free and draw ids like rebuilds.

## Kinematic

What a car lift's hold and release do (BaseModularVehicle.DisablePhysics / EnablePhysics), read from UnityPlayer.so 26139947.
- `isKinematic` (Rigidbody +0xbd; setter 0xda5640) makes each collider of a list (below) again, one by one. A WheelCollider's
  Cleanup (0x1737b50) only frees its slot while other wheels hold the vehicle, and its Create (0x17370d0) takes that slot
  again: the vehicle, its compressions and its low speed timers stay. Off also redoes the mass (0xda86a0), then wakes.
- The vehicle manager (0x15c3af0, 0x15c4630) updates every vehicle, a kinematic body's too: compressions and timers
  follow the held pose. CarPhysics' 1e-5 motor torque makes an update wake a body that sleeps, and
  PhysX puts a held one to sleep two steps later (`BodySim::deactivateKinematic`): a held car sleeps every third step.
- So after 10 s without moving CarPhysics switches a held car's wheels off, as a free one's. The last wheel off frees the vehicle and its
  constraints. Without a vehicle a held body falls asleep, and CarPhysics leaves the wheels of a sleeping kinematic body off.
- A new vehicle (0x15bcb90, 0x1dcf620) runs `PxVehicleNoDrive::setToRestState`: a dynamic body's velocity and forces go
  to zero when the first wheel comes on.
- WakeUp (0xda85a0), Sleep (0xdac090) and AddForceAtPosition (0xda8150) return at once on a kinematic body; a pose set
  from the Transform wakes it (0x15b0de0).
- Let go with wheels: the springs act in the first step. Without: one step of free fall, the wheels come on in the next.
- Which colliders `isKinematic` makes again: those of the Rigidbody's own list (+0x40), which activation (0xda5110) handles apart
  from the actor's shapes; WheelCollider code tail-calls the same helper (0x1738cf0 → 0xd61120), so the list is taken to be the wheels.
- Its one mass round (0xda86a0) leaves no trace in body2World: re-rounding it turns a freely falling car's exact 0° angles into
  others (accept-more-v4, 74.753 and 88.191 s). Ours hands the actor its frame only when that changed while held (modules
  joined on the lift: accept-commands-v2's car 24941). TODO(exact): why vanilla's shows none.
- The wheels' frames are ours' from when the car joined; making them at the held pose changed no measured bit.
- When: the FixedUpdate after the frame whose command seated the player (`clocks::fixed::order_steps`).

## Constraint ids

Ours: rsf-physx `constraint_pool` (the pool), `given_ids` (ids set on our scene's constraints), rsf-server
`physx/wheel_ids` (who holds which) and `physx/wheel_stand_ins`. Addresses are UnityPlayer.so 26139947.
- Pool: the last freed id comes back first, freed ids only after the step; freeing the highest shrinks the range.
- Wheels: the first makes a vehicle with 2 slots; with no slot free a new one with 2 more is made, then the old one
  freed. One constraint, so one id, per 4 slots (0x17370d0, 0x1735640).
- Re-insert: a shape that brings an actor outside an aggregate to 129 moves it into one of its own, out of the scene
  and back (0x15b0e60). Assumed: the aggregate stays when shapes leave.
- Free: the last wheel switched off frees the vehicle and its ids (0x1737b50): a horse's after 5 s at rest,
  CarPhysics' after 10 s.
- Order: the save's file order at load, children's colliders after all entities; assumed later: kills, then spawns
  by net id. A sidecar takes its root's wheels, its hinge body's, then its joint; the ram's door comes first.
- Solve: ids descending in blocks of four; fewer than four left over are solved one by one, which rounds differently.
  A lane reaches the others by its presence only (`a_lane_beside_a_car_counts_by_its_presence_only`).
  A body's second constraint, and the wheels of both bodies of a joint, sit one solver partition further: a crane's
  second block of wheels is solved with the sidecars' (`a_second_constraint_shares_a_block_with_jointed_cars`).
- Stand-ins: a resting horse, sidecar bike or crane without a body of its own is a shapeless body with its wheels as a
  PxVehicle; a sidecar's hinge body is a second one, joined to the first by the hinge. Its RigidSim id is a reserved one (`World::reserve_rigid_id`): the vehicle's id is its kinematic actor's, and PhysX reads
  RigidSim ids for shape pairs and queries only.

## Hinge

`rsf_physx::hinge`: the PxD6Joint words Unity makes of a HingeJoint, from its serialized fields (vehiclebodies.json
`hinges`). Every word but pointers and the derived c2b equals a ram's live joint (tap ramland-6).
- Actor 0 is the hinge's body, actor 1 the connected one. The frame is the axis turned half round X, so limits swap
  sign: upper = −min, lower = −max. The spring is the twist drive, an acceleration.
- The anchors come through the world position when the joint is made, so they keep its rounding (0.01 → 0.0100002).
- Frame 1's rotation is `PxQuat(PxMat33)` of the hinge's axis, its −Y and their cross as unit vectors seen from the
  connected body. Unity's joint holds it as given; stock normalizes it (joints.cpp writes it back).
- `useSpring` off (`BatteringRam.OpenDoor`) keeps the D6 joint: 0xd64110 sets a twist drive of zeroes and wakes both
  bodies (joint handler 0x15b2790). A revolute joint given a spring is made anew. Read from the code, in no capture.
- Assumed: the roundings of a turned ram's frames, in no capture.
- `BatteringRam.DoorAngle` is the door Transform's `localEulerAngles.x`, not `HingeJoint.angle`.

## Ram server plan (data/tracked/ram-physics.toml)

Parked (main, 2026-12-28): player features first, and the gate can't reward it (its ordinary entries run physx 0).

There, only with `+rsf.physx 1`: the ram's body with 6 wheels, its door with 2, the hinge (physx/cars.rs, car_door.rs),
CarPhysics and `BatteringRam.VehicleFixedUpdate` (vehicle/ram_px.rs), wheel speed and door angle sent and saved
(vehicle/engine/ground_save.rs `ram_wheel_and_door`). With physx 0 a ram repeats its save's values, or 0/90 if spawned:
right for a ram asleep from the load on, wrong for one that moves.

Don't turn physx on for ram entries: 10 recordings at fa7988d49 (base bcccaf267, both with physx on), 8 wrong actions
fixed and 161 newly wrong (inv5-beartrap-s31 78, deaths4-sleeperwound-s23 78, combat3-metabolism-s2 5). Of the moving
rams' sends at vanilla's network times none is equal in those three (0 of 816, 675, 366).

Resume in this order:
1. Step 6 of ramland-6, the first on the ground: steps 0-5 are bit-exact. Suspect, untested: the constraint ids (§ Solve
   order); try vanilla's as given ids. Without the trike and horses the ram's blocks would draw (0, 7), the reversed order.
2. deaths4-sleeperwound-s23: the ram parts from vanilla's in its first step. Compare the contacts it spawns with.
3. inv5-beartrap-s31: the ram is 15 m from vanilla's at t 10.6 and 46 m at t 90; cause unknown.
4. Sleep.

Also open: `OpenDoor` (`useSpring` off, the impulse), the broken door's gib, a loaded ram's door (it starts closed), a
recorded drive to compare with. Live entries: the scene holds the whole map's vehicle history, so the free ids at window
start are unknown; one seed from a recorded cids line at load is approved.

## Open

- Known residual (2026-12-02, wired anyway: breadth then exact): steps with an active sticky-tyre or susp-limit
  constraint differ by ≤ 512 ulp (≤ 2e-7 m/s) with bit-equal constraint data. Narrowed in § Solver vs UnityPlayer:
  batching explains 38 steps; the rest was our body2World seed (fixed exact-solver-3); 1 step left at 1 ulp.
- Wired breadth-first (§ Wiring); not yet compared against a captured driven session.
