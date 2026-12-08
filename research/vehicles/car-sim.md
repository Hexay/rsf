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
- 0x28 (closest point on bounds, out/car-sim/cpob.s; `Rigidbody.ClosestPointOnBounds` 0x8429c0 → 0xda7ac0 issues
  it too): ported (push 2). Actor vfuncs +0x98 getGlobalPose, +0xb8 getNbShapes, +0xc0 getShapes (8 at a time),
  +0xe0 getCMassLocalPose (no shapes: world COM); shape +0xa0 getLocalPose, +0x50 getGeometry. Pose = PxTransform
  source order. `0x2021870` = `PxGeometryQuery::getWorldBounds` (PX_SIMD_GUARD: MXCSR 0x9fc0, restores old & ~0x3f)
  → `Gu::computeBounds` 0x201ec50 (jump table 0x3a8698 by type+1: sphere 0x201ecb7, capsule 0x201ee26, box
  0x201ef54, convex 0x201f068: padded bounds at mesh+0x20, tight flag geom+0x28 bit 0, hull vertex count u8 +0x46,
  polygon count u8 +0x47, polygons ptr +0x48 (20 B each, vertices after); helper 0x201f9b0 = transformNoEmptyTest
  with scale). Then Unity's AABB nearest point (centre/extents ×0.5), strict `best > sqr`; inside → the query
  point and +0. Out-buffer point stays stale stack when no shape beats FLT_MAX (port: `None`).
- `GetAccumulatedForce()`/`GetAccumulatedTorque()` exist parameterless (fixedDeltaTime; out/car-sim/rigidbody.cs:808,
  825), and the tap's `ProbeValue.Getter` already takes a `Name()` step (tools/tap/src/ProbeValue.cs:150): the
  probe needs no tap change.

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
- Push 2 (pure, unwired): `rigid::closest::closest_point_on_bounds` (slot 0x28) over `rigid::bounds::world_bounds`
  (getWorldBounds; every op through `Fz`, FTZ/DAZ with x86's after-rounding tininess); `math::physx::quat_mul`.
  Oracle line `cp` (tools/unity-native/oracle_rigid.c, the rigid lines split out of physx_oracle.c) runs vanilla's
  0x15b18e0 over fake actor/shape vtables; `rsf-physics closest-check`: 2 × 100,000 bodies (0–11 shapes, a
  twentieth near the origin with subnormal inputs), 0 differ; with FTZ/DAZ removed 3,615 differ. Unit cases
  `rigid::tests::closest_point_on_bounds_matches_native` (incl. the DAZ one). force-check reuses the new
  bin/oracle_lines.rs (still 0 differ). Car shapes (out/car-sim/car-colliders.txt, `rsf-physics list --prefix
  assets/content/vehicles/modularcar/ --detail`): 489 box, 564 capsule, 53 sphere, 1 convex (2module_fuel_tank).

- Push 3 (tap probe, step 3a): `CarShapesTap` (tools/tap, `RSF_TAP_CAR_SHAPES=1` → `<OUT>/carshapes.txt`) calls
  the car actor's own vtable at each `ModularCar.ModuleHurt` (getNbShapes/getShapes/getGlobalPose/getCMassLocalPose,
  shape getLocalPose/getGeometry, as slot 0x28 does) and maps each shape to the Collider whose native object is its
  userData (+0x10); `dxf pre|post` lines around `BaseVehicle.DoExplosionForce` read the accumulators (vfuncs below).
  Runs: scratchpad car-sim/shapes.sh under `locked.sh vanilla` → out/car-sim/shapes/{hurt-crude,hurt-load}/
  (shapes-r1/: the first run, no dxf lines). Findings:
  - Every enabled Collider under the car is a shape of its Rigidbody, all matched (`rb 1`): chassis, each module's,
    module sub-entities (fuel tank's interaction box), deployables parented into a module (camper bbq), triggers too
    (prevent_building, PlayerRepelTrigger, MountTrigger, PlayerHurtRearTrigger; layers 18/29). No WheelCollider
    shapes. crude car (cockpit_with_engine + 2module_fuel_tank) 51 shapes, falling to 50 and 47 as parts die;
    hurt-load camper car 79.
  - getShapes order is not hierarchy order (s0 prevent_building, s1 socket_fueltank/FuelPoint, chassis capsules at
    s2 and s14–17, PlayerHurtRearTrigger last): attach/detach history. It only matters to slot 0x28 on an exact tie
    (strictly smaller wins) and to anything summing over shapes (mass properties).
  - Local poses carry ulp noise (q.x 0x32bbbd2e on unrotated capsules); a child entity's drift by ulps between
    frames (bbq, frames 57123 vs 57139). Unity derives them from transforms (rsf-physx local_pose.rs, MatInv).
  - The fuel tank's two MeshColliders are convex (20 verts, tight) with mesh scale (1.0000001, 0.99999994, 1):
    `world_bounds`' scaled-convex `None` is hit. TODO: port the scaled convex bounds (helper 0x201f9b0).
  - NpRigidDynamic vtable 0x221bcc8 (from the probe's `vt`, slots via out/car-sim/relocs.txt): +0xf0 getMass
    0x1ebd2d0 (`invMass > 0 ? 1/invMass : 0`), +0x178 addForce 0x1eba3e0 / +0x180 addTorque 0x1ebb380 →
    addSpatialForce 0x1eba500 (eFORCE: `F·invMass`; torque through `transformInertiaTensor(invI, PxMat33Padded(
    body2World.q))`) → Scb 0x1eb3110 → Sc::BodyCore 0x1fa52b0 (`+=` per lane into SimStateData at core+0xb0:
    +0 linAcc, +0x10 angAcc, +0x20 linDv, +0x30 angDv). Getters +0x1f8/+0x1f0/+0x208/+0x200 read those; +0x210
    (0x1ebc0d0) = the world inertia (the 3×3 inverse of that global inverse). Object layout: core at +0x80, invI
    core+0x80, invMass core+0x8c, body2World q/p core+0xc0. Disassembly: out/car-sim/{addforce,addtorque,
    addspatial,getmass,v1f0,v1f8,v200,v208,v210}.s.
  - `Rigidbody.mass` (get 0xda8df0) is Unity's cached float (native Rigidbody +0xa0), not PhysX's getMass.
  - Open: within one frame the world inertia read (`iw`) changes between two hurts (hurt-load, 4531d52a →
    4531d52d): body2World q moved between them. Cause: § Push 4.
- Push 4 (car body state, step 3b). rsf-physics `rigid::body::Body` (held as `rsf_vehicle::car::Car::body`; no new
  Component) holds what the Rigidbody reads derive from: Unity's cached mass, PhysX invMass/invI, body2Actor
  (cmass), body2World, the four SimStateData accumulators. Native ports, scalar f32 in native order: getGlobalPose
  (+0x98 → 0x1ebdf30), getMass, getMassSpaceInertiaTensor (+0x108, 0x1ebd480: `x == 0 ? 0 : 1/x`), addForce /
  addTorque eFORCE (0x1eba500), GetAccumulatedForce/Torque (slots 0x24/0x25), world inertia (+0x210), setGlobalPose
  (+0xa0, 0x1eb8920). Oracle: physx_oracle `ac` lines (vanilla's own vfuncs on a fake NpRigidDynamic) vs
  `rsf-physics body-check`: 100k cases, 0 differ. Recorded crude-car state through `ac` gives vanilla's
  rigidBody.position/rotation/mass/inertiaTensor/GetAccumulatedForce bits exactly.
  - Vector keys: include.txt adds `rigidBody.Px*` (tools/tap ProbePx.cs: raw core words, accumulators zero when
    SimStateData is absent or kinematic). rsf-server vehicle/car_body_vector.rs sets the Px keys, mass, centerOfMass,
    inertiaTensorRotation, and holds position/rotation/inertiaTensor/GetAccumulated*() (step `FIXED_DT`).
  - The same-frame body2World change. Trigger: a module's `RefreshConditionals` (VehicleModuleCamper.
    PostConditionalRefresh moves the bbq/storage/seat child transforms, VehicleModuleCamper.cs:223–256); where it
    toggles colliders, invI changes too (rc lines across hurt-load). At the next sync (any Rigidbody API with
    autoSyncTransforms on, e.g. AddExplosionForce's 0xd871a0, or a probe read) Unity re-derives the automatic
    inertia: the diagonal keeps its bits, body2Actor q moves by ulps (camper car, frame 43719: 398975c6 ba8f308b →
    39897655 ba8f2f4e), body2World is rebuilt (be1d49c3 → be1d49c0). ProbePx syncs first (push 5), so a pre's Px words and
    rigidBody.position/rotation agree (recapture: getGlobalPose of the Px words = the recorded pose, 17 of 17).
    The write, from CarPxHook's vtable-swap log (out/car-sim/shapes/hurt-load/carshapes.txt `px` lines): no
    setGlobalPose; two rounds of `setMass(44b9a001)` (Unity's cached mass stays 44b9a000), `setMassSpaceInertiaTensor
    (it)` (same bits), `setCMassLocalPose(q unnormalized, explicit COM)`: round 1 q 3dbf97c5 39897618 ba8f302e
    3f7ee08e, round 2 3dbf97c5 39897656 ba8f2f4f 3f7ee08e. Each setCMassLocalPose normalizes q and rebuilds
    `body2World = getGlobalPose() · cmass'` (ported: `Body::set_cmass_local_pose`); the two-call chain through the
    native `sc` oracle gives vanilla's be1d49c0 … 4399b61f bit-exact, one call or setGlobalPose misses by 1–3 ulps.
    166 such rounds over the hurt-load run: every refresh that moves a child collider. Open (step d): the q Unity's
    automatic inertia computes from the shapes, per round, and why two rounds. Until then a vector whose call
    syncs after a refresh (the camper's third hurt) starts from the recorded post-hurt state only through its pre.
- Push 5 (wire add_explosion_force, step 3c). mount_env.rs `add_explosion_force` → `Body::add_explosion_force`:
  `rigid::body::shape_list` (the `rigidBody.PxShapes` record words, tools/tap PxShapes.cs) →
  `closest::closest_point_on_bounds` → `explosion_force` → addForce/addTorque. Scaled convex (the fuel tank's
  PxMeshScale, an ulp off 1) now handled: bounds.rs `mesh_rot` = PxMat33(q)·PxMeshScale::toMat33 (closest-check kind
  4 → `cp` type 5: 100k, 0 differ; `--lines <file>` replays a recorded body's cp line). Recorded shapes: crude car 51
  (4 sphere, 19 capsule, 26 box, 2 tight scaled convex), camper car 79 (no convex).
  - Gotcha (2026-12-02): PxShapes.Record read the convex "vertices" at mesh+0x48 (ConvexHullData.mPolygons), so the
    crude car's convex words were hull polygons. Fixed (fix-convexcook); hurt-crude's four Hurt vector files
    recaptured with the real vertices (out/car-sim/vec2): RSF_VECTORS=Hurt 0 fail, Storage.Hurt #48/#97 now pass.
  - Found by the wiring: `BaseCombatEntity.Hurt(float, …)` (combat/hurt_call.rs, AcceptPropagatedDamage's) put the
    HitInfo at the module's local Transform; vanilla `transform.position` is world. Fixed (`world_frame`).
  - Probe: `*VehicleModule*.Hurt state rigidBody.*` (state keys record on every node: the car's), ProbePx syncs
    transforms first. hurt-load / hurt-crude recaptured in full (one run per dir; src `vec-<sys>#N` from the run dir
    name, so extract from `out/car-sim/vecn/vec-<sys>/probe.jsonl`).
  - Bench RSF_VECTORS=Hurt: 0 fail; 10 known lines, all the in-call re-derive (pre→post PxInvInertia/PxBody2WorldQ
    change inside the call: hurt-load 0/1/4/12–15/18, hurt-crude 136/158; mount_env TODO(exact)). Not claimable until
    step d: ModuleHurt keeps a TODO(exact) callee and known lines.
- Push 6 (step d1, the in-call re-derive). Three native ports, each checked against UnityPlayer.so by an oracle line:
  - `rigid::mass` = Unity's automatic update 0x15c2aa0 over PhysX's setMassAndUpdateInertia (0x1e6ea70 → 0x1e6e840,
    computeMassAndInertia 0x1e6f1b0, PxDiagonalize). Trigger shapes skipped; the explicit COM; getMass = 1/invMass
    (why the hook log shows setMass(44b9a001)). `mass-check` (`ma` lines, oracle_mass.c): 100k random bodies of
    0–40 shapes, 0 differ; the 17 recorded ModuleHurt bodies, 0 differ.
  - `rigid::shape_pose::box_local_pose` = BoxCollider's shape pose in its body (0xd65520: center through the
    collider chain, the world rotation as a matrix, both into the body transform's frame, Shoemake back, lane-paired
    norms). `pose-check` (`rp` lines, oracle_pose.c): 300k random chains incl. negative scales, 0 differ.
    NpShape::setLocalPose (0x1ed4b30) normalizes q as setCMassLocalPose does.
  - Found with CarPxHook's shape hook (a stub keeping the return address): each re-placed shape is
    BoxCollider 0xd650a0 → command 0x1000000e → setLocalPose, then the Rigidbody update 0xd7a850. One mass round per
    shape: the camper's two rounds are the bbq's two boxes (Collision, Art/kitchen_extractor_hood), round 1 with the
    hood still at its old pose.
  - Vector key `rigidBody.PxShapeOwners` (tools/tap PxShapes.Owners): per shape the owning entity, collider kind,
    center and the transform levels below the entity. rsf-server vehicle/car_sync.rs: the camper's `set_child_pose`
    queues the child (`Body::moved`); a sync (`add_explosion_force`, the probe's synced reads) re-places each queued
    owner's shapes in getShapes order and re-derives after each (`Body::sync_moved`).
  - GetAccumulatedForce/Torque read the body unsynced [inferred: vec-hurt-load#18's torque is in the frame before a
    refresh that came after its AddExplosionForce; its Px keys and rigidBody.rotation are in the frame after].
  - hurt-load / hurt-crude recaptured (the new key; PxShapes in the flags layout). Bench RSF_VECTORS=Hurt: 8 of the
    10 known lines cleared (hurt-load's known.txt gone). Left: hurt-crude #136/#158, where the refresh deactivates a
    fuel-tank conditional and 3 shapes leave the actor (50 → 47); ours has no shape removal yet.
- Push 7 (step d1 rest, shape removal). The hook log (CarPxHook, now with each round's shape count) shows a
  conditional going inactive inside `RefreshConditionals`: per collider one detach and one mass round
  (#136: 50 → 49 → 48 → 47 in the tank 4015's refresh; #158: 47 → 46 in the cockpit-engine 4009's). The detach is
  NpShapeManager::detachShape's `replaceWithLast`: post slots 30/33/38 = pre 48/49/47, removal order 33, 30, 38.
  - Order: by conditional index, then by the collider's index in the conditional GameObject's
    `GetComponentsInChildren<Collider>(true)`. PxShapeOwners now ends with every conditional that holds the collider,
    nested ones included, with the collider's order under each. #158's single shape is Glass_COL (conditional 11),
    nested under Front_B_COL (conditional 3).
  - rsf-server conditionals/mod.rs `refresh_car`: each conditional left inactive → car_sync `conditional_off` →
    `Body::remove_conditional_shapes` (`swap_remove` + `update_mass_distribution` per shape). That is a no-op when the
    body holds none of the conditional's shapes, so a load-time refresh and duplicate conditionals (the fuel tank
    lists the same 4 GameObjects twice) cost nothing. TODO(exact): activation re-attaching shapes.
  - Found on the way: truth vehiclemodules.json had no 2module_fuel_tank def (VehicleModuleDump read defs only from
    preset spawns, and no preset has the tank), so ours never refreshed the tank. The dumper now adds every
    `module_entities` prefab from a lone spawn. Staged: out/car-sim/vehiclemodules.staged.json = the installed dump
    + that one def; a full re-dump moves other modules' collider centres by 1–2 ulp (spawn order) and reshuffles
    `cars`.
  - hurt-load / hurt-crude recaptured (the new tags). Bench RSF_VECTORS=Hurt on the staged dump: 144 pass, 2 known
    (#48/#97, Vis order), 0 fail. On the installed dump: #158 passes, #136 is known until the install.
- Push 8 (the two TODO(exact)s on the Hurt path, plus OnDied's).
  - Sync by change tick: car_sync `synced` re-places every owner whose chain (owner up to the car) had a pose
    component (`Transform`, `Parented`, `StoredRotation`) assigned since the body's last sync (`Car::synced_tick`, a
    Bevy change tick), which is how Unity's transform-change dispatch treats any assignment. That replaces the camper's
    `mark_moved` queue. The bench stamps the baseline before the call (`mark_all_synced`: the probe read pre synced);
    an unstamped body (0, the vector's setters reset it) counts as synced, because the bench checks held pre keys
    before the call.
  - Re-attach: `Body::detached` keeps what a deactivation took. `refresh_car` runs RefreshConditional's SetActive in
    index order; an off→on conditional re-attaches its detached colliders whose every holding conditional is active
    at that point (PhysX attachShape appends), in their order under it [inferred: the same order as the detach
    rounds], then one mass round each. A box is placed from the transforms; another kind keeps its stored pose,
    else `unimplemented!` when its chain moved since the last sync.
  - ModularCar.OnDied: DismountAllPlayers (BaseVehicle's) and ModularCarCodeLock.RemoveLock (code cleared in
    `DiskOnly`, `hasLock` off in `Restored`, network update), in vanilla's order.
  - Install A/B (staged vs installed vehiclemodules, one HEAD binary, B via an env wrapper): 0 DIFF of 228. A
    positive control (B with no file) DIFFs vehicles3-deepsea (it has a fuel-tank car), so the env reaches the replay
    children.
  - Bench, installed / staged: Hurt 143 pass + 3 known / 144 + 2, 0 fail; TrySpawnExplosion 4 + 2 known on both.
    #49/#98 are not stale (the Hurt filter never ran them).
  - Coordinator installed the staged dump (out/truth/26139947/vehiclemodules.json = cf1aa683…, backup
    `.bak-20261125-carsim`); hurt-crude #136 dropped from known.txt (it passes). ModularCar.ModuleHurt (26/26) and
    BaseVehicleModule.Hurt (53/53) pass every vector with 0 skip, but are NOT claimed: two TODO(exact)s block it.
    `Car::body` exists only for vectors (live servers: step d2), and rsf-physics mass.rs's ill-conditioned-tensor
    fallback returns Err (a reachable callee hole).
- Push 9 (the ill-conditioned-inertia fallback, ExtRigidBodyExt.cpp:80–99).
  - Native: computeMassAndDiagInertia 0x1e70fb0 (out/car-sim/cmdi.s) calls the actor's vfunc +0x50
    (getWorldBounds, inflation 0x160548 = 1.01f) and +0x98 (getGlobalPose), then inlines transformFast(pose⁻¹),
    setBox (zero half extents skipped in the volume) and scaleDensity(massOut / box mass): the diagonal only, an
    identity frame, the centre of mass kept. Its eDEBUG_WARNING returns early on a zero error mask (+0x16c).
  - NpRigidDynamic::getWorldBounds 0x1ebcbd0 (vtable 0x221bcc8 + 0x50, relocation 0x221bd18) runs under
    PX_SIMD_GUARD (MXCSR 0x9fc0). NpShapeManager::getWorldBounds 0x1ed68b0 starts from PxBounds3::empty()
    (±0x7e7fffff), takes each shape's computeBounds at actor·local (inlined PxTransform product), and joins them by
    minss/maxss with the running bounds first. Then centre (min+max)·0.5 ± ((max−min)·0.5)·inflation.
  - Ported: rsf-physics rigid/bounds.rs `actor_world_bounds` (FTZ pose product) and rigid/mass_aabb.rs
    `box_tensor`; `set_mass_and_update_inertia` takes the actor's answers lazily.
  - Oracles (physx_oracle):
    - `ma` lines carry the fake actor's +0x50/+0x98 answers and echo the inflation. mass-check now adds rod bodies:
      200k cases, 32,602 through the fallback, 0 differ.
    - `wb` lines (oracle_rigid.c) call 0x1ebcbd0 on a fake NpRigidDynamic: NpShapeManager at +0x28/+0x30, NpShape
      pose +0x70, geometry +0x98. `closest-check --bounds`: 100k cases, subnormal mixes included, 0 differ.
  - Hurt path TODO(exact)s left: `Car::body` exists only for vectors (step d2).
- Push 10 (census handover: BaseEntity.GetLocalVelocity on RHIBs).
  - Vanilla BaseVehicle.GetLocalVelocityServer (BaseVehicle.cs:591): `rigidBody.linearVelocity`, zero without a body.
    Ours reads the `Track` velocity (`base_vehicle::local_velocity_server`).
  - vehicle/velocity_vector.rs: the `rigidBody.linearVelocity` probe key, settable on a BaseVehicle (into `Track`).
    include.txt records it as `BaseEntity.GetLocalVelocity state`.
  - Recapture: probes-gen `--fns BaseEntity.GetLocalVelocity --cap 2 --max 24`, then `repro run data/repro/gather.txt
    --reset --seed 1` on the private clone (out/botfarm/car-sim/r1). 24 RHIB vectors replace passive-gather's 18,
    whose pre lacked the velocity; their 18 known lines are dropped.
  - Bench: GetLocalVelocity 24/24 pass. Full: 2437 pass, 305 known, 506 skip, 54 fail-unmodelled, 0 fail.
- Push 11: the d2 (c) harness (§ d2 (c)); test only, no runtime change.
- Push 12 (emit finder: 53 emitted vectors unbound at `BaseVehicle.Hurt(HitInfo)`).
  - Vanilla BaseVehicle.cs:829: `DoExplosionForce(info)`, then `base.Hurt(info)`.
  - Ours: car_damage.rs `base_vehicle_hurt` (rsf_vehicle `vehicle_hurt` over mount_env, then BaseCombatEntity.Hurt).
    BaseVehicleModule.Hurt's base call goes through it. mount_env `body_kinematic` answers `None` for no `rigidBody`
    before its modular-car check (a module has none, so its DoExplosionForce exits there).
  - Push 13 routes every other BaseVehicle's own hit (combat::structure::hurt) through it too. The subclass prefixes
    (TrainCar RecentlySpawned, RidableHorse IsForSale, TrainEngine engineDamage, ModularCar propagation) are not
    ported. A rigidBody off a modular car answers `body_kinematic` None, TODO(exact): no body, so the push is dropped.
    A/B vs a895edf30: control 0/231; AB 99 DIFF, all coverage.json gaining BaseVehicle.Hurt, statediff 0.
- Push 14: the subclass prefixes, in vehicle/vehicle_hurt.rs (`hurt` dispatches; each port runs BaseCombatEntity.Hurt's
  `Die` and returns whether it ran, OnDied staying with structure::hurt's caller).
  - TrainCar.Hurt: `RecentlySpawned` (`initialSpawnTime + 2 s`, stamped by train_car `spawn` in `BogieYaws`).
  - TrainEngine.Hurt: TODO(exact): engineLocalOffset needs the `engineWorldCol` BoxCollider pose, which no truth has
    (entities.json names it only; the collider library keeps no names), so EngineDamageOverTime never trips.
  - RidableHorse.Hurt: `IsForSale` (Reserved2). Vectors: data/repro/horse-rocket.txt on the private clone, 4 in
    data/vectors/server/hurt; 2 pass, 2 known (the killing blasts: vanilla's OnDied runs inside Hurt). Extracted from a
    run dir named `horse-rocket-r2`: rsf-vectors run_all keys a capture's probed set by the bare src run name, so a
    plain `r2` shared passive-gather's (its ScaleDamage callee failed #1/#2 in the unfiltered bench only).
  - A/B (merged f2b0e5183 vs master d90713aa7, all 232 entries): control 0 DIFF; 232 coverage.json-only, statediff 0.
  - ModularCar.Hurt: PropagateDamageToModules(0.5/n, 0.9/n, null) when alive, unprotected and not Decay. Its port's
    ignore module is now `Option<Entity>` (PropagateDamage vectors 12/12).
  - Vector-Skip for the other three and get_RecentlySpawned: no census calls (no capture reaches a train or a car's own
    root; car blasts land on modules).
  - Vector-Skip: no BaseVehicle.Hurt capture; every BaseVehicleModule.Hurt vector runs it (the non-virtual base call).
- Push 15: the layer matrix (truth layers.json, tools/truth LayerDump; equals DropOracle's former MATRIX_26139947).
  - weapons::flight `body_mask`: a thrown body's layer row (explosives.json root layer, else its library colliders':
    the recorder, 20). Layer 20 ignores 17 (Player (Server)), so a thrown body never meets its thrower's capsule; no
    creator filter (DoThrowImpl has none).
  - rsf-physx `scene_cfg` and the item-physics cell filter read the same truth; a missing file fails startup.
  - A/B (merged 878596e5c vs master 1db73bd9b, RSF_LAYERS_JSON staged): control 0; one DIFF, mount-dpvshallow:
    recorder 33105 rests unparented as vanilla's; state≠ 113→125 from its newly paired fields (rest pose: no settle,
    TODO W4; ownership and storageBox deploy fields not ported). Regress-Accept on 9d5b3f091.
  - rsf-physx lib tests segfault when run in parallel, on master too (concurrent PhysX worlds); serial passes.
- Push 16: the thrown recorder and DoValidationChecks.
  - RecorderTool.SetUpThrownWeapon (OwnerID, the cassette into its inventory, the tool's ownership share); a thrown
    non-explosive runs the full ServerInit (its StorageContainer inventory).
  - vehicle::track `claim_fresh`: a thrown body never claims a vehicle track (its pose pins fought the flight Body).
  - ThrownWeapon.DoValidationChecks: a mounted or parented thrower throws from `eyes.position`, anyone else must pass
    ValidateEyePos; `canThrowUnderwater`, `canThrowFromHelicopter` (BasePlayer.IsInAHelicopter).
  - A/B (ca2776d19 vs master 8b94648f0, all 232): control 0; 232 coverage-only `instrumented`; 4 det-spawns site lines;
    19 recorder entries closer to vanilla (13 fewer action diffs, 6 equal, none more).
  - Residual: vanilla's same-frame resends repeat its `_NetworkCache` bytes (no `ownership` until the next
    invalidation); net_cache models only the flag, so ours shows the ownership one send early.
  - Regress-Accept gather8-auto-s12 (differ 32→37, unmapped 1): our noclip holds the player against scrap heli 33223's
    layer-28 part (its saved pose, not vanilla's settled one), so ValidateEyePos passes from the teleport point and
    the DoDrop vanilla refused goes through. Fix: fix-heli-noclip (saved bodies take their first-sighting pose).

## d2 (live `Car::body`)

Plan: (a) collider data (physorder's walk_prefab depth-first order + colliders5.bin re-bake, then ours on top: isTrigger,
conditional membership, prefab-inactive parts), (b) native setters below, (c) spawn-time body against vector bodies,
(d) load/attach history. The recorded shape order is the attach/detach history (hurt-load car 151633: 79 shapes,
chassis/engine/camper/seating interleaved), and mass sums and bounds unions run in it.
- Bake list: the ballista (physorder ColliderPoseOracle: 19 solid colliders in vanilla, 16 parts ours).
- Bounds: rsf-physics math/px_bounds.rs (physorder's exact PhysX computeBounds); none hand-rolled in the bake.

### (b) Unity's Rigidbody mass setters (UnityPlayer.so 26139947)

Native Rigidbody fields: +0x50 actor, +0x58 scene, +0x78 tensor rotation (q), +0x88 centre of mass, +0x94..+0x9c
inertia tensor, +0xa0 mass, +0xba automatic COM, +0xbb automatic tensor, +0xbd (gates every update; unnamed).
Dispatch slots below are the Rigidbody table (.bss 0x2332f50, out/car-sim/icalls-rb-table.json).

- `rigidBody.mass` (icall 0x842470 → 0xda8d00): clamp `m' = m < 1e-7 (0x33d6bf95) ? 1e-7 : minss(1e9 (0x4e6e6b28), m)`
  (minss returns its second operand on NaN: m), store +0xa0, slot 3 (0x15b0d30 → actor +0xe8 `setMass(m')`). Then,
  unless +0xbd: automatic tensor → UpdateMassDistribution (0xda86a0); else the +0xac hook (bff3a0, no PhysX call).
- `rigidBody.centerOfMass` (icall 0x842570 → 0xda8e60): returns when the stored COM equals it (ucomiss per lane) and
  automatic COM is already off. Stores +0x88, clears +0xba; automatic tensor → UpdateMassDistribution; else slot 0x20
  (COM only, tensor kept) and the +0xac hook.
- UpdateMassDistribution 0xda86a0: needs actor, scene, !+0xbd and (+0xba | +0xbb). Packs {rotation, tensor, COM,
  explicitCOM = !+0xba, explicitTensor = !+0xbb} → slot 0x23 (0x15b1670 → 0x15c2aa0). Then, with +0xb0 ≠ 0 and
  automatic tensor, 0xda7080: re-places the actor pose from the Transform (slot 8) and re-issues slots 0x1f/0x21,
  0x12/0x13, 0x1c/0x1d, 0x15 (not read further; +0xb0 unnamed).
- 0x15c2aa0 (out/car-sim/umd.s): scans shapes (getNbShapes +0xb8, getShapes +0xc0 eight at a time) for the first whose
  flags (+0x138) lack eTRIGGER (4) and whose geometry type (+0x40) ≠ 6 (heightfield).
  - Found: `PxRigidBodyExt::setMassAndUpdateInertia` 0x1e6ea70(actor, getMass(), explicitCOM ? &COM : NULL, false) —
    rsf-physics `rigid::mass::set_mass_and_update_inertia`. Explicit tensor: getCMassLocalPose, q = stored rotation,
    setCMassLocalPose (+0xd8), then setMassSpaceInertiaTensor (+0x100, stored tensor).
  - None (no shapes, or triggers/heightfields only): cmass p = explicitCOM ? COM : 0. Explicit tensor: q = stored
    rotation, tensor = stored; else q = identity (0x15d400), tensor = (1, 1, 1) (0x14fcd0). setMassSpaceInertiaTensor
    first, then setCMassLocalPose (the reverse of the found path's order).
- 0xc49b00 (both setters, when the byte 0x22b1aa4 is set): an object change notification, no PhysX dispatch.
- Collider detach/attach rounds: push 7 (`replaceWithLast`, one mass round per collider) and push 8 (append).

### (c) oracle harness

`cargo test --profile sim -p rsf-server --test server car_body_oracle -- --ignored --nocapture` (`RSF_VECTORS_COLLIDERS` for a
staged bake, `RSF_CAR_BODY_OUT` for per-car JSON lines). vehicle/car_live.rs rebuilds each recorded car's colliders
from the library (owners depth first, parts in library order) and matches them bitwise against `PxShapeOwners`
(owner, kind, centre, levels), via `ServerPort::check` in the vector's pre world. Report per car: matched, ours-only,
vanilla-only, common order prefix, and one mass round in our order (full matches only).
- Baseline (pre-re-bake library, 2026-11-26): 86 cars in 86 vectors; 4,323 of 4,758 recorded shapes matched bit for bit
  (ours 8,672: the library keeps colliders under inactive conditionals and on owners vanilla leaves off, and has no
  triggers); 0 order-equal, so no mass round yet.
- Pose check (car_live `pose_check`, staged carbodies.json via `RSF_CARBODIES_JSON`; per kind [equal, differ, no
  truth], run out/car-sim/carbody-live2): flags all equal (box 2475, sphere 326, capsule 1769); pose 15/2460 box,
  0 sphere/capsule; geom box 207/2268, sphere 84/242, capsule 511/1258; meshes (140) no truth. The diffs are ulps:
  a vector's shapes were attached at the car's spawn pose, ours are computed at the vector's (settled) pose, so
  vectors can't settle pose or lossyScale geometry; the attach-time oracle below does.
- Attach-time oracle (tests/car_attach.rs over out/car-sim/hist5, CarShapesTap ` tf`/` owner`/` oi`/` ochain`):
  live's own truth collider (owner prefab, index `oi`) at the dump's car pose is bit-exact on every first attach:
  box 363+1017, sphere 38+106, capsule 130+372 (crude+load). Misses: PlayerHurtRearTrigger's re-attach (2; a toggle,
  dumped later than it attached). Search stats: where several truth colliders fit, all build live's words.
  - Capsule rotation: the collider's world rotation × the axis turn (Y (0,0,−H,H), Z (0,H,0,H)), then the relative
    matrix (shape_pose::capsule_local_rotation); quaternion products after the matrix were 33/127.
  - Geometry: engine lossyScale (math::lossy) at the attach-time pose.

### (d) attach history (CarShapesTap `RSF_TAP_CAR_SHAPES_HISTORY=1`, out/car-sim/hist/{hurt-crude,hurt-load})

- Instantiate: the car prefab's enabled colliders on active GameObjects, `GetComponentsInChildren<Collider>(true)`
  order (tap ` gc <i>`), triggers included, WheelColliders never on the actor. SetParent into the car appends the
  child hierarchy's colliders in its gc order; a conditional going inactive detaches by `replaceWithLast`; active appends.
- A load parents children before the car's ServerInit, in file order; PostServerLoad drops a camper's
  heatSource/comfortSource triggers.
- AddMass (BaseModularVehicle.cs:417): `local = InverseTransformPoint(module.position)`, `n = T+m`,
  `real = real*(T/n) + (local+com)*(m/n)` per lane in f32; then SetMass, then SetCOM `Scale(real, GetCOMMultiplier())`.
  Init (chassis 440d4000) reproduces bit for bit; cockpit/tank differ by ulps in y/z because `local` is the module's
  world position read back through the car's (tilted) transform, not the socket offset.
- Truth: tools/truth CarBodyDump → carbodies.json (installed out/truth/26139947, f9138f332).
- Live: rsf-server vehicle/car_body_live.rs — `create` at engine::server_init (mass, car's + parented colliders,
  InitShared AddMass), `attach` on children::parenting::set_parent and attached_modules::added (+ AddMass).
  TODO(exact) list at its head: integration (pose), heat-source toggles, IsGrounded (WheelCollider) in the COM
  multiplier, child order (net id vs parenting order).

### (e) detaches (data/scenarios/car-detach.txt; out/car-sim/hist7, `RSF_TAP_CAR_PX_INIT=1` px calls from creation)

- Every detach is NpShapeManager's swap_remove plus one mass round (setMass, setMassSpaceInertiaTensor,
  setCMassLocalPose at the shape count after it), triggers included.
- ModularCar.VehicleFixedUpdate: the first one after creation detaches PlayerHurtFrontTrigger then RearTrigger; a
  toggle back on appends. A killed module: ModuleEntityRemoved's RemoveMass (one setMass/COM round at the old count),
  then its colliders leave in their collider (`oi`) order, a round each (rear seats: 15 shapes, 63 → 48); list order
  and reverse orders don't fit.
- Live: vehicle/car_body_detach.rs (`destroyed` from entity::kill after the children; `hurt_trigger` from
  hurt::frame per physics step, the same on/off hurt_volume gives the trigger).
- Oracle tests/car_detach.rs (`RSF_CAR_HIST`): each dump-to-dump change replayed that way, then one round at the
  later dump's mass/COM: detach at fixed 7 + 4 (car-detach, hurt-crude) and attach 13 + 9 equal in order, inertia
  and mass frame; fuel-tank cars (mesh) not replayable. Conditional detaches (refresh) follow conditional order, not
  oi (conditionals::set_actives, not this path).
- Found: a loaded camper's bbq hood shape is re-posed between dumps with no detach (one per capture): a moved
  child's setLocalPose, not ported on the live body. TODO(exact).
- Not ported on removal: RefreshModulesExcept, UpdateMountFlags.
- Convex: carbodies `mesh` name → truth convexhulls.json hull (body_data::attach_hulls at load);
  attach::convex_shape_words (box pose at a zero centre, eTIGHT_BOUNDS, lossyScale as the mesh scale, the hull's
  Record words). car_attach: the fuel tank's 2 shapes pose/geometry equal; car_detach: the fuel-tank car's own-list
  round 239/239, its detaches equal.

## d3 (integration)

- Capture: data/scenarios/car-fall.txt (a bare 3-socket chassis from 40 m, a 2-socket one from 25 m) with
  CarShapesTap's VehicleFixedUpdate dumps, which now carry ` lv`/` av` (Rigidbody velocities), ` damp` (drag,
  angularDrag: 0.25, 1.5), ` sleep`, ` fdt` (0.0625), ` t`; out/car-sim/hist8.
- rsf-physics rigid/integrate.rs `Body::integrate` (DyBodyCoreIntegrator.h: unconstrained velocity, then
  integrateCore with no solver deltas) on Body's new `lin_vel`/`ang_vel`, from body2World (the actor pose derives
  from it; integrating the actor pose was 1 ulp off at one step of 39). Oracle tests/car_fall.rs: every free-flight
  step bit-exact in velocity and actor pose (51 and 40 steps) until the wheels/chassis touch the ground.
- Not yet: accumulated forces (CarPhysics' tyre forces, explosion forces) into the step, WheelCollider suspension
  (PhysX vehicle SDK), chassis contacts (solver), sleeping; unwired on the server.

## Files read

- CarPhysics.cs:149–557 (ctor zero friction, FixedUpdate, steer, suspension, local frame); BaseVehicle.cs:835 DoExplosionForce.
- crates/rsf-server/src/vehicle/engine/mount_env.rs:47–59 (body_kinematic, no-op add_explosion_force);
  crates/rsf-vehicle/src/mountable.rs:107–119 (do_explosion_force, exact).
- crates/rsf-physics/src/math/unity.rs:114 rotate_native = the force calls' world-COM lane order.
- out/car-sim: cpob.s (0x15b18e0), cb.s (0x201ec50), aef.s:55–129 (the three 0x28 calls; buffer at rsp+0x10).
- out/physx/src geomutils/src/GuBounds.cpp:53–367 (computeBounds), GuGeometryQuery.cpp:314 (getWorldBounds),
  pxshared PxQuat.h:366 (operator*), PxTransform.h:136 (transform).

## Next

Steps 1–3c done (pushes 2–5). Capture: scratchpad car-sim/capture.sh under `locked.sh vanilla` (clone
rust-builds/26139947-car-sim, port 29560, TAP_BIN out/car-sim/tap-bin); hurt-load needs the private save + .map in
out/car-sim/veh26r6 (tap-run copies both). Regenerate tomls with `probes-gen --fns` in the HEAD toml's fn order.
- Claim ModularCar.ModuleHurt / BaseVehicleModule.Hurt once car_body_live's TODO(exact)s close (§ d2 (d)): a live
  body exists now, but its pose is the transform's (no integration), convex hulls and trigger toggles are missing.
- Step d2 rest: car integration (CarPhysics FixedUpdate → body2world), then WheelCollider (IsGrounded); moved-child
  shape re-pose (§ d2 (e)).
- Gotcha: never overwrite shared out/regress/<entry> or truth inputs in place before your push lands.
