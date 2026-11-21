# PhysX stage 14 plan: vehicles as real PhysX bodies (2026-11-11)

Plan only, nothing implemented. Why: stage 12 § Findings 2 and 4. Awake vehicles share the drop's
solver task and batching, and kinematic replicas make no contact constraints, so exact piles need
real vehicle bodies. Current handling: docs/server/VEHICLES.md (poses pinned via `vehicle_tracks`),
docs/server/PHYSX.md (entity colliders under a kinematic Rigidbody are statics).
Sources: decompile of 26139947 (read only). Prefab values marked *bake* are serialized prefab data,
not code, and have to come from the truth mod.

## 1. Who owns a dynamic Rigidbody

| Type (Type.Method) | Idle / parked | Driven | Wheel model | Per-step forces (server) |
|---|---|---|---|---|
| ModularCar (`BaseModularVehicle` + `CarPhysics<T>`) | dynamic, sleeps after 10 s still; `CarSettings.kinematicWhileAsleep` *bake* can make it kinematic; kinematic while the module set changes (`BaseModularVehicle` ~l.181/187, flag Reserved6) | dynamic | Unity WheelCollider, zero forward/sideways friction; CarPhysics computes tyre forces itself from `GetGroundHit` and applies them with `AddForceAtPosition` (`CarPhysics.FixedUpdate`, ~l.807) | suspension (WheelCollider), drive/brake/side friction, mass = `TotalMass` of modules, CoM = module CoM × `GetCOMMultiplier` (`BaseModularVehicle.RefreshMass`-area ~l.368) |
| Bike / motorbike (+ sidecar body) (`Bike`) | dynamic, CarPhysics sleep; sidecar's body mirrors kinematic/sleep state | dynamic | WheelCollider + CarPhysics | as car; CoM = `centreOfMassTransform` |
| Snowmobile | dynamic, CarPhysics sleep | dynamic | WheelCollider + CarPhysics | as car + terrain-type friction |
| Siege weapons (`BaseSiegeWeapon`: ram, catapult, siege tower, ballista) | dynamic; `canSleep` false while pulled/driven, true otherwise | dynamic | WheelCollider + CarPhysics | pull force `AddForceAtPosition(dir·mass)` (`DoPullAction`) |
| BasicCar (legacy sedan) | dynamic | dynamic | WheelCollider | own wheel code |
| HotAirBalloon | dynamic (kinematic only while transfer-protected) | — | none | lift at `buoyancyPoint` scaled by inflation, random horizontal jitter from `UnityEngine.Random` (~l.527/680–697), wind |
| Boats: RHIB/rowboat (`MotorRowboat`), Tugboat, Kayak, PlayerBoat, `BaseSubmarine`/SubmarineDuo | dynamic; `Buoyancy.CheckSleepState` (InvokeRandomized 0.5/5 ± 1 s) calls `Sleep`; `BaseBoat.GoToSleep`; PlayerBoat kinematic in some states (~l.511–545) | dynamic | none | `Buoyancy` component forces per point (~l.702), thrust at `thrustPoint`, correction forces, angular damping set per step (`MotorRowboat` ~l.532), PlayerBoat drag-by-angle |
| DPV (`DiverPropulsionVehicle`, BaseMountable) | dynamic, Buoyancy, linear damping switched mounted/unmounted | dynamic | none | climb force, stabilising torque |
| Minicopter / ScrapHeli / AttackHeli (`PlayerHelicopter` : `BaseHelicopter`) | dynamic; explicit `Sleep` when grounded and no driver (~l.822–847); kinematic while transfer-protected | dynamic | WheelCollider (`ApplyWheelForce` brakes landing gear) | hover force `mass·g·hoverForceScale` along up, input torques (`BaseHelicopter` ~l.320) |
| RidableHorse | dynamic, sleeps when idle and not led (~l.1630–1660) | dynamic | one WheelCollider (ground contact) | gait force, braking `-v·mass·k`, slope forces (~l.1749–1909) |
| Sled | dynamic, sleeps when unmounted | dynamic | none | push/nudge impulses, snow friction |
| Drone | dynamic in flight; set kinematic when grounded and asleep (~l.437–475) | dynamic | none | `AddForce(Acceleration)` |
| TrainCar / TrainEngine / CompleteTrain | has a Rigidbody, but moves along `TrainTrackSpline` by writing `transform.position` (~l.748/760); `CompleteTrain.SleepAll` | track-driven | none | none from PhysX: a kinematic-like mover |
| Bradley (`M2BradleyPhysics`), CargoShip, CH47, PatrolHelicopter | NPC/event; out of scope for parked piles | | Bradley: WheelCollider | |

Shared: `BaseVehicle.VehicleFixedUpdate` tracks wake/sleep (`OnServerWake`/`OnServerSleep`, flag
Reserved7 = asleep && unmounted); transfer protection sets kinematic and forces
`CollisionDetectionMode.Discrete` (~l.1414–1427), restoring the saved mode. Interpolation, CCD mode,
drag, angular drag, mass (other than ModularCar/PlayerBoat), `maxAngularVelocity`, solver
iterations, sleepThreshold: all prefab *bake*.

**WheelCollider = PhysX vehicle SDK.** Unity's WheelCollider is a wrapper over PhysX's vehicle
module (PxVehicleNoDrive-style wheels: raycast suspension query, spring/damper, tyre model, sub-steps;
`ConfigureVehicleSubsteps(1000, 1, 1)` in `CarPhysics` ctor maps to the PxVehicle sub-step setting).
Facepunch zeroes the friction curves and does the tyre forces in C#, so the SDK contributes the
suspension raycast, spring force, and `GetGroundHit`. We must run PxVehicle 4.1.2 (it ships in the
same PhysX 4.1.2 tree we already link) with Unity's exact setup: the batched suspension raycast
query, wheel sim data, update order (Unity runs `PxVehicleUpdates` in its pre-simulate step).

## 2. Data to bake (truth mod, new `VehiclePhysicsDump.cs`)

What exists: components.json carries mount anchors, dismount points, hurt/parent triggers
(`VehicleDump.cs`), no Rigidbody, no WheelCollider, no PhysicMaterial for vehicles (grep: zero
hits). `DropOracle.BodyFields` / `DropWorld` already read Rigidbody fields and `sharedMaterial`
for drops; reuse their serializers. `PxIds.cs` gives native actor/shape pointers, so the mod can
also dump native Px values (mass, inertia tensor, CoM pose, flags) to check our creation.

Per vehicle prefab (and per car module prefab, plus each module's mass and local CoM):
- Rigidbody: mass, drag, angularDrag, CoM (auto or set; note the code overrides it), inertia
  tensor + rotation (auto vs explicit), interpolation, collisionDetectionMode, constraints,
  maxAngularVelocity, maxDepenetrationVelocity, solverIterations/velocityIterations, sleepThreshold,
  useGravity, isKinematic default.
- Every non-trigger collider under the body: kind (box/sphere/capsule/mesh convex), local pose in
  body space, size, layer, PhysicMaterial (static/dynamic friction, bounciness, combine modes),
  contactOffset. Convex meshes: vertex data from the bundle (rsf-assets) or the cooked hull dump.
- WheelCollider: mass, radius, suspensionDistance, suspensionSpring (spring, damper,
  targetPosition), forceAppPointDistance, center, wheelDampingRate, friction curves, layer mask.
- Script fields: `CarSettings` (canSleep, kinematicWhileAsleep, drive/brake params),
  `disable_wheels_when_sleeping`, Buoyancy points (position, size, waveHeight scale), helicopter
  hover/torque scales, balloon lift params.
- Native check: dumped Px body + shape values per spawned vehicle at boot, oracle-style.

## 3. What must be ported, by goal

**Minimum for the batching issue (settling after boot).** Stage 12 saw 27–34 awake bodies right
after boot. They are saved vehicles waking on load and settling until the 10 s CarPhysics rule
(cars, bikes, siege) or Buoyancy/heli sleep puts them down. Needed:
1. Vehicles spawned as PxRigidDynamic with baked mass/CoM/inertia/colliders/materials, created in
   vanilla's order (load order → actor order → island/batching order). Our RigidSim IDs must match
   (stage 11/12 forced-ID machinery).
2. Gravity + contacts only for cars/bikes is **not** enough: the WheelColliders hold them up. Need
   PxVehicle suspension (raycast + spring) with zero-friction tyres, plus CarPhysics' parked branch:
   brake/side-friction forces with zero throttle (`CarPhysics.FixedUpdate`, ~l.250–810) and the
   sleep rule (10 s since last moving, 0.25 m/s / 0.25 rad/s thresholds, `lastMovingTime`,
   `kinematicWhileAsleep`, wheel disable).
3. Balloons: lift/inflation forces and the `UnityEngine.Random` jitter. That RNG is Unity's global
   Xorshift, so its state must be shared with other vanilla draws: likely only feasible pinned
   (pin the jitter vectors per step from a tap) or from a quiet boot.
4. Boats/subs/DPV: Buoyancy forces need the water level per point (WaterLevel, waves). Ocean
   waves are time-driven; for a pile near shore this is a large port. Defer; pin poses as now.
5. Script order: Unity FixedUpdate order of these MonoBehaviours vs the drop. Forces are
   accumulated before simulate, so order only matters for RNG and for reads of poses.

**Driven / mounted.** Everything above plus input (pinned from the replay's ticks), engine model
(`VehicleEngineController`, gears), steering, helicopter input torques, horse gait state machine,
boat thrust. This is the full vehicle port; poses then come from our sim, not `vehicle_tracks`.

**Asleep.** A sleeping body costs nothing in the solver, but it must exist as a dynamic actor
(its wake on contact is part of the island). An asleep kinematic body (kinematicWhileAsleep) is a
static-like actor: as today.

## 4. Size, order, risks

Stages (Rust lines in `item_physics/physx/` → new `vehicle_physx/`, each ≤300-line file):
- S14a bake: `VehiclePhysicsDump.cs` (~250 C#) + loader (~200 Rust). Native-value oracle for the
  spawned actors (~150 C#).
- S14b bodies: vehicle actor creation, colliders/materials, load-order IDs, sleep/wake mirroring to
  `BaseVehicle` flags (~500 Rust, 3 files). Exit: boot oracle shows same awake set and same per-step
  body2World for a parked-on-flat Sled/siege weapon (no wheels needed? siege has wheels; Sled is the
  first wheel-less ground case).
- S14c PxVehicle: FFI for PxVehicleNoDrive + batched suspension queries, Unity's wheel setup
  (~600 Rust + C++ shim ~300). Exit: a parked ModularCar/Bike settles bit-exact vs vanilla boot.
- S14d CarPhysics parked branch + sleep rule (~400). Exit: stage-12 wood pile with 27–34 awake
  vehicles matches vanilla's step-9 split.
- S14e balloons/helis/horses parked (~400), RNG pins for the balloon jitter.
- S14f buoyancy (boats, subs, DPV) (~700 + water level port, unknown size).
- S14g driven vehicles (engine, input, all types) (~2500+), retire `vehicle_tracks` per type.
Total: S14a–d ≈ 2 300 lines, 4 stages, enough for the batching goal on land; full port ≈ 6 000+.

Vanilla C# in vehicle physics, from a 2026-11-21 grep survey with the horse excluded: about 7 000 lines.
- Wheels: CarPhysics 840. Unity's WheelCollider handles suspension only, and both friction curves
  are zeroed, so tyre forces are C#.
- Buoyancy: ~1 170, plus PlayerBoat's own ~250 and WaterLevel/WaterSystem ~1 370 for waves.
- Per-FixedUpdate forces: heli ~250, boats ~600, balloon ~200, siege ~250, sled/drone ~150,
  bike/snowmobile ~250.
- Sleep/wake: ~200.
- Collision damage: ~350. car_damage.rs and heli_damage.rs already take an impulse.
- Trains: no forces (rsf-vehicle train.rs is complete).
- rsf-physx has no add_force or PxVehicle FFI yet, and its dynamic shapes are primitives only.
Heli SAM sleep measured in S14e's scope: fix-vehicles57 (git history of research/vehicles-handover.md § Open).

Risks:
- **Unity's WheelCollider glue is closed source** (UnityEngine.PhysicsModule native). Its PxVehicle
  config (wheel sim data from the collider, sub-step thresholds, query filter, which update call,
  when the raycast batch runs relative to simulate) has to be recovered by probing native values
  (PxIds-style pointer reads) and/or disassembling UnityPlayer. Largest unknown.
- PxVehicle tyre model must be neutralized exactly as zero-friction curves do; any residual
  force breaks bit-exactness.
- Load order and RigidSim IDs of vehicles vs. trees/drops; vehicles spawned per boot
  (VehicleSpawner, monuments) vary per boot as stage 12 noted.
- Balloon `UnityEngine.Random` and boat waves: time/RNG coupled, likely pinned.
- Linux libm vs MSVC (memory: linux-libm-parity): C# `Mathf` sin/cos/pow in CarPhysics forces
  differ on Linux; same fix path as other ported math.
- Multithreaded solver: island/task split depends on body count; we already match vanilla's
  thread/task setup for drops; more bodies widen any remaining mismatch.
- Scope: cargo feature `physx` stays off by default; pins remain the default path.
