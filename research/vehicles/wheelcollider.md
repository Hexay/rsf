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

## Results (`car-spike`, crates/rsf-physx/src/bin/car_spike.rs)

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
- Not yet ours: the centre offsets we derive are 1–47 ulp (x/z) and 432 ulp (y) off Unity's; sprung masses
  match here but come from ResetSprungMasses' recompute (0x1735830). Port that derivation.

## Open

- Full step (`car-spike --full`: CarPhysics forces + vehicle + simulate against the next dump).
- Unity's centre-offset and sprung-mass derivation (0x1735830).
- Path: link physxvehicle into the server's `physx` feature, or port the stock suspension path into rsf-physics.
