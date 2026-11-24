# Car rigidbody simulation (fix-car-sim)

Worktree /srv/agents/work/rf-car-sim, branch fix-car-sim (from origin/master 23385e883). Logs and disassembly:
out/car-sim/ (`up.dis` = `objdump -d` of the install's UnityPlayer.so, `fde.txt` = .eh_frame function ranges,
`aef.s`/`afap.s`/`cpob.s` = the functions below). Vanilla clone: /srv/agents/work/rust-builds/26139947-car-sim
(port 29560). Previous line: research/vehicles/exact-pass.md § Car rigidbody pass (branch fix-car-rigidbody).

## Scope

Goal: ModularCar's server physics exact. Blocker it serves: ModularCar.ModuleHurt and BaseVehicleModule.Hurt reach
`BaseVehicle.DoExplosionForce` → `MountEnv::add_explosion_force`, a no-op `TODO(exact)` (engine/mount_env.rs).

### What vanilla runs per FixedUpdate (CarPhysics.cs, decomp 26139947)

- `ModularCar.VehicleFixedUpdate` → `CarPhysics.FixedUpdate(dt, speed)` (CarPhysics.cs:186): COM change → per-wheel
  `forceDistance`; wake/sleep (`canSleep`, 10 s after the last >0.25 m/s move, `kinematicWhileAsleep` false on every
  car prefab, truth entities.json); drag every 0.25 s (`linearDamping`, `angularDamping`); per wheel:
  `motorTorque = 1e-5`, `brakeTorque` 0/1000/10000 (handbrakes), `steerAngle`, `UpdateSuspension`
  (`WheelCollider.GetGroundHit`, then `GamePhysics.Trace` down the wheel for the hit point/normal), `AdjustHitForces`,
  `UpdateLocalFrame` (`GetPointVelocity`), `ComputeTyreForces`, `ApplyTyreForces` (`AddForceAtPosition` × 2, mode
  Force), `ComputeOverallForces`. Tyre friction is Rust's own: `forwardFriction`/`sidewaysFriction` stiffness 0
  (ctor :177), so the WheelCollider contributes suspension + ground query only.
  `ConfigureVehicleSubsteps(1000, 1, 1)` on wheel 0.
- Then PhysX `simulate`: gravity, damping, the accumulated accelerations, the WheelColliders' suspension
  (PhysX vehicle SDK inside UnityPlayer.so, its suspension raycasts are scene queries: fix-physorder's ordering line),
  chassis contacts (PGS/TGS solver), sleeping.

### Native, read from UnityPlayer.so (build 26139947)

Icall offsets: tools/truth `unitymath_icalls` now also dumps Rigidbody/WheelCollider/Collider/Physics, and
`RSF_TRUTH_PEEK=<hex,…>` reads runtime-installed pointers (staged out/car-sim/icalls-rb-table.json). Physics calls go
through a runtime dispatch at .bss 0x22ba0d8 (= 0x15c1f40): `cmd & 0x3c000000` picks a table, `cmd & 0xc3ffffff`
the slot; the Rigidbody table is .bss 0x2332f50 (slot → handler: 2 flags 0x15b0cc0, 8 pose 0x15b0e20, 0x10 addForce
0x15b12b0, 0x11 addTorque 0x15b12f0, 0x21 COM local 0x15b15b0, 0x24 accumulated force 0x15b1680, 0x25 torque
0x15b1720, 0x28 closest point on bounds 0x15b18e0).

- `Rigidbody.AddExplosionForce` (icall 0x8429b0 → 0xda7b60): needs flags bit 4 (dynamic). `p' = pos − (0, up, 0)`.
  Query 0x28 at `pos` gives `sqrDist`; with `up ≠ 0` a second query at `p'` gives the application point, else the
  first's. Falloff `radius > 1e-6 ? (t < 0 ? 1 : 1 − min(1, t)) : 1`, `t = sqrt(sqrDist) / radius`. Direction
  `d = closest − p'`, normalised when `|d| > 1e-6`; else `d = worldCOM − p'` **unnormalised** when `|d| > 1e-5`, else
  (0, 1, 0). Force `d · (falloff · force)`, then `AddForceAtPosition(F, closest, mode)`.
- `AddForceAtPosition` (0xda8150): returns on F == 0 (all |lanes| 0). worldCOM = `rotate_native(q, comLocal) + p`
  (lane order checked against rsf-physics `math::unity::rotate_native`); `T = r × F`, r = point − worldCOM, SSE lanes
  `F.yzx·r − r.yzx·F` then (1, 2, 0); cmd 0x10 addForce(F, mode, wake) and 0x11 addTorque(T, mode, wake).
- 0x10 handler: `PxRigidBody::addForce` (vtable +0x178), mode 5 → 3. PhysX stores eFORCE as an acceleration
  (F·invMass; torque through the world inverse inertia) and wakes the body.
- `GetAccumulatedForce(step)` (0x24): `m·a + m·(1/step)·Δv` (vfuncs +0xf0 mass, +0x1f8 / +0x1f0). Vectors can record
  it: post-state of the car's body after ModuleHurt (pre is 0 between simulates; the hurt comes from Update).
- 0x28 (closest point on bounds, out/car-sim/cpob.s): per shape (getShapes vfunc +0xc0, 8 at a time), the world
  pose (actor × shape-local, inlined SSE: a sse-lift candidate), `0x2021870` = MXCSR 0x9fc0 (**FTZ/DAZ on**) around
  `Gu::computeBounds(bounds, geom, pose, 0, inflation 1.0)` (0x201ec50, 3.4 KB, per geometry type), the nearest AABB
  point; FLT_MAX start; no shapes: vfunc +0xe0. Not yet transcribed.

### What rsf-physics has

Scene queries only (PHYSICS.md): no rigid bodies, no solver, no WheelCollider. Cars move by the pinned vanilla
track (vehicle/track.rs, pin `vehicle_tracks`), which already carries every push. `item_physics` spheres are a
server-side approximation (no rotation, no contacts). Reusable: `math::unity::rotate_native`, the box/capsule
`computeBounds` extents used by the sweep scene layer.

### Size

- Exact AddExplosionForce at the call (force, torque, application point): Unity layer (ported here) + closest point
  on bounds (computeBounds per collider of the car hierarchy: chassis + every module's colliders) + mass/inertia
  (torque → angular acceleration; inertia from PhysX mass properties of every shape).
- Integration (free body, gravity, damping, velocity/pose update): bounded, PhysX `integrateCore` + solver
  body setup.
- WheelCollider suspension: PhysX vehicle SDK (suspension raycasts, spring/damper, sprung masses): large.
- Chassis contacts: PhysX PGS/TGS solver, bit-exact: very large; out of scope for one line.

## Pushes

- Push 1 (pure, unwired): rsf-physics `rigid::force` — `explosion_force` (Unity layer of AddExplosionForce over a
  closest-point query) and `force_at_position` (world COM, torque); native oracle line `ef` in
  tools/unity-native/physx_oracle.c runs vanilla's own 0xda7b60 + 0xda8150 against a fake dispatch;
  `rsf-physics force-check`: 100,000 random calls (55,685 reach a force call), 0 differ; 7 branch cases as the
  unit test `rigid::tests`. Build the oracle: `cc -O1 -o out/car-sim/physx_oracle tools/unity-native/physx_oracle.c -ldl`.
  Clone 26139947-car-sim removed after the three icall boots (`RSF_TRUTH_ONLY=unitymath_icalls`, ~3 min each).
- Not claimable yet: add_explosion_force still has no caller-side exact path (the 0x28 query, PhysX's acceleration
  conversion, and a body to hold it); ModuleHurt/BaseVehicleModule.Hurt stay unclaimed.

## Files read

- CarPhysics.cs:149–557 (ctor zero friction, FixedUpdate, steer, suspension, local frame); BaseVehicle.cs:835 DoExplosionForce.
- crates/rsf-server/src/vehicle/engine/mount_env.rs:47–59 (body_kinematic, no-op add_explosion_force);
  crates/rsf-vehicle/src/mountable.rs:107–119 (do_explosion_force, exact).
- crates/rsf-physics/src/math/unity.rs:114 rotate_native = the force calls' world-COM lane order.

## Next

Coordinator-confirmed order (ccdd78093 accepted, next wave):
1. Port 0x28 (`computeBounds` per shape, nearest point), pure, native-checked (extend the `ef` fake or add a line
   over live shape words, as `hf` does).
2. Probe: add it yourself through data/vector-probes/server/include.txt (`*VehicleModule*.Hurt state …` /
   `ModularCar.ModuleHurt state …`) plus a recapture (hurt-load, hurt-crude: see exact-pass.md for their commands).
   GetAccumulatedForce/Torque are methods: the tap's `ProbeValue.Walk` (tools/tap/src/ProbeValue.cs:40) reads
   fields/properties only, so it needs a method step.
3. Wire `add_explosion_force` (engine/mount_env.rs:59) behind the pin: write the force/torque to the car's existing
   body state (no new Component/Resource), byte A/B, then claim.
- Gotcha: never overwrite shared out/regress/<entry> or truth inputs in place before your push lands; A/B new
  captures through a private dir or override.
2. Mass/inertia (`PxRigidBodyExt::updateMassAndInertia` as Unity calls it) for the torque's acceleration.
3. Integration, then WheelCollider.
