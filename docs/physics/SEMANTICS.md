# rsf-physics — semantics worth knowing

Part of docs/physics/PHYSICS.md (API, pipeline). Oracles and fits: ORACLE.md, NATIVE-ORACLE.md.

- **Body frames are state.** To reproduce a captured PhysX body, write its raw body2World and body2Actor;
  setGlobalPose + setCMassLocalPose round through each other (1 ulp of world y, 50–250 ulp of spring force in the
  WheelCollider spike: research/vehicles/wheelcollider.md).
- **Two terrains.** A cached server applies the `.map` "terrain" layer to the TerrainCollider
  (GenerateTerrainMesh.cs:11, `RunOnCache`) and afterwards reloads `TerrainMeta.HeightMap` from
  "height" (GenerateTextures.cs:18). Physics uses "terrain"; `terrain_height/normal` use "height".
- **Prefab roots are stored inactive** in the scene bundles; spawning activates them. Inactive
  objects below the root are skipped.
- **Server-side preprocessing.** `RealmedCollider` (every tree) keeps the `ClientCollider` (trunk
  mesh) and removes the `ServerCollider` (capsule r 0.4) unless `tree.simplified_collider` (default
  false; RealmedCollider.cs); the bake drops it. Baking both made the capsule swallow real-client
  bark hits (melee "Line of sight entity", found with `task replay`). `Server Cull` tags and
  `RealmedRemove` are not handled yet.
- **`maxDistance` is a hard limit.** BV4's scaled-mesh path reaches `1e-3` past it (`Collider.Raycast`
  golden), but `Physics.Raycast` returns nothing beyond it: 1,200 short rays ending 0.3–2 mm before
  scaled meshes, vanilla 0 hits (`tests/edge_probes.rs` writes the probes; 99.92 % agree after the
  clip in `world/query.rs`).
- **Placement pose** is `Quaternion.Euler` (native ZXY), the Transform store-normalise, map scale
  replacing the root's `localScale` (GameManager.cs:82); children compose child-upward with Unity's
  native `CalculateGlobalPosition` spelling. A mesh's scale is the engine's `lossyScale`,
  `diag(R(q_world)⁻¹·RS_world)` (`math/lossy.rs`). On a unit-scale chain it rounds to 1 ± 1 ulp,
  and PhysX's bitwise `PxMeshScale::isIdentity` then picks the scaled BV4 path. It is exact
  against all 400 Linux oracle rows (`lossy_scale` in rsf-server's `unity_math_cal.json`), the 58
  mirrored ones included: under a negative scale the world rotation folds each child through
  `scaleMulQuat` (`math::unity::scale_mul_quat`: a vector lane's sign flipped by the product of
  the other two axes' scale signs), no renormalisation. Primitives keep the product of local scales: the engine value there made
  regress probes worse (world-paint 1504→1790), and the oracle buckets did not move.
- **Rigidbody compound shapes.** Child colliders of an entity's root Rigidbody are shapes of one
  actor: Unity hands PhysX the shape's local position as worldToLocal·(localToWorld·c) in f32
  (`math::unity::local_in_body`) and the actor pose `getNormalized`, then `PxTransform::transform`
  (`ColliderLibrary::instantiate_body`). Far from the origin this lands on the world's ulp grid,
  not on the static chain composition. Server entities opt in by type
  (`rsf-server entity::colliders::ROOT_BODY`, today `JunkPileWater` only).
- **`Collider.excludeLayers`** is baked per part (colliders.bin `RSFPHY03`); map statics keep
  theirs by collider index (`PhysicsWorld::static_excludes`), entity colliders through the
  library by prefab. AntiHack's `IsColliderBlocking` skips either when it excludes layer 12.
- **Terrain-ignore volumes.** A GameObject with a `TerrainCollisionTrigger` (serialized fields
  exactly `Center`/`Size`; `EnvironmentVolume` has `Type`/`NetworkType` beside them — the walk
  does not resolve `m_Script`) bakes its trigger collider — the GameObject's first collider, a box
  resized to the volume's `Center`/`Size`, else an added box — into the library's `ignores`
  (a trailing `IGNR` section of the 03 file: pre-volume readers stop before it), never into the
  solid parts. `PhysicsWorld::terrain_ignored(pos, r)` = `TerrainCollision.GetIgnore`;
  `GamePhysics` (HandleIgnoreCollision), the server's AntiHack `Env::terrain_ignore` and dropped
  items use it. 26139947 bake: 2234 volumes, 93 placed on the 1000/12345 map (tunnels, caves).
  `rsf-physics probe … --near R [--stringpool F]` lists the placements around a point with their
  part and volume counts.
- **Prevent_Building colliders.** Every enabled layer-29 collider, trigger or solid (solids stay
  in the world too), bakes into a `PRVB` section after `IGNR` (an empty `IGNR` is written so
  pre-PRVB readers stop cleanly), each with its GameObject's `PreventBuildingMonumentTag`
  monument name (`AttachedMonument` → `MonumentInfo.displayPhrase.legacyEnglish`; "" untagged;
  `autoFindMonument` not resolved — oil rigs, underwater labs). `PhysicsWorld::prevent_building
  (&Volume)` lists the ones a volume overlaps; `DeployVolume.Check` (Collide) reads it. 26139947
  map: harbor_2, lighthouse, substation, fishing village and oil rig volumes.
- **Triggers.** The install's `globalgamemanagers` PhysicsManager has `m_QueriesHitTriggers` = 1
  (byte after `m_QueriesHitBackfaces`; nothing in the decompile sets `Physics.queriesHitTriggers`),
  so a vanilla query with `QueryTriggerInteraction.UseGlobal` (the default of bare `Physics.*`, of
  `QueryParameters`, and of `GamePhysics.Trace*/CheckSphere/CheckCapsule/CheckOBB`) or `Collide`
  hits triggers; `GamePhysics.LineOfSight*`, `OverlapSphere` and the generic `Check*<T>` pass
  `Ignore`. The bake keeps every enabled trigger collider (terrain-ignore and Prevent_Building
  ones too) with its own meshes and destroyers in the `.trig` sidecar beside `colliders5.bin`
  (`library/triggers.rs`, `codec_triggers.rs`, magic `RSFTRG01`): the main file stays byte-identical,
  so older readers never see them, and a library without the sidecar has none. 26139947: 7960
  triggers, 6392 on layer 18, 1445 on 29, 58 on 26 (bushes), the rest ≤ 26 per layer.
  `PhysicsWorld` holds the map's in a BVH (`set_static_triggers`, destroyers applied) and entity
  ones in their own dynamic set (`add_trigger`; rsf-server `EntityTriggers`, placed and moved with
  the solids); `ColliderRef::Trigger`. Queries see them only with `QueryFilter::with_triggers()`,
  set per call site where vanilla's would hit them; today `SpawnDistribution.Sample` only.
- **Prefab root scale.** A part's chain starts below the root (a placement's TRS is the root's),
  but `Instantiate` keeps the prefab root's `localScale`, so a spawned or restored entity's
  `lossyScale` starts there (cacti: 1.495), and `ResourceEntity/BushEntity.InitShared` multiplies
  the decor scale into it. The bake writes non-unit root scales to the `.root` sidecar
  (`library/roots.rs`, magic `RSFRSC01`; 26139947: 87 prefabs); rsf-server `bounds::scale_of`
  falls back to it, `populate::decor_scale` starts from it. `SpawnHandler.Validate` still checks
  with scale one.
- **Door collider groups.** `Door.UpdateColliderStates` (ServerInit, OnFlagsChanged) sets each
  `ClosedColliderRoots` GameObject active iff neither Open nor Busy and each `BusyColliderRoots`
  one iff Busy; a door's other colliders are untouched. The bake writes the closed and busy
  roots' part indices into the prefab's parts to the `.door` sidecar (`library/door_groups.rs`,
  magic `RSFDOR02` with poses; `RSFDOR01` still reads); it only adds data, `colliders5.bin` is unchanged. 26139947: 3 prefabs, the
  garage doors (`wall.frame.garagedoor`, its industrial skin, `gasstationwidegaragedoor`); the
  wall one has 17 busy slats (`collider1..N`, active in the prefab). rsf-server
  `base::door_colliders` instantiates entity doors by flags; a library without the sidecar has no
  groups and doors keep the all-or-nothing leaves (`door_model::on_flags_changed`).
  **Known gap:** every other reader instantiates all parts, so busy slats are always solid there:
  `PhysicsWorld::from_map` statics (`world/build.rs`; monument-nested doors), rsf-server
  `npc/navbuild` (`collect.rs`, `statics.rs`), rsf-game `physics.rs`, `rsf-physics probe|list`.
  Wire them through `ColliderLibrary::door_groups` (at rest: drop `busy`, keep `closed`).
  `task physics:bake physics:bv4 PHYS_OUT=out/physics-stage/<you>` stages a bake beside the live one.
- **Part paths.** The `.ppth` sidecar (`library/part_paths.rs`, RSFPTH01) holds each part's
  GameObject path from the root's child down (`/`-joined names, truth `fieldposes.json`'s `path`),
  so a reader keys a part on the field that references it. Install: rebake (only `.ppth` is new).
- **Vine tree stump.** `VineSwingingTree.InitShared` disables `StumpCollider` (enabled in the
  prefab), so a standing vine tree has only its full-tree mesh; the bake keeps both. rsf-server's
  `physics::load_with_prefabs` (`gather::vine_colliders::remove_stumps`) drops the part at the
  field's path from the library before the map statics are built, so map-placed trees (statics
  until a save's entity replaces them) lack it too; it blocked `SpawnDistribution.Sample`'s
  placement ray, which vanilla's passes. Without `.ppth` it keeps both.
- **Runtime collider toggles.** The bake keeps every collider a prefab has active; vanilla's
  entities `SetActive` some at runtime (the list, and which ours ports: research/collider-toggles.md,
  `tools/coltoggle.py`). A per-entity toggle is a `keep` filter in `entity::colliders::own_parts`
  that drops the parts under the field's GameObjects (`entity::field_parts`, by part path), with its
  state on an existing component and a `move_colliders` on each flip: `HotAirBalloon.balloonColliders`
  (`vehicle::balloon_colliders`), elevators' `FloorBlockerVolume` and lifts' `MovementCollider`
  (`deployable::elevator::colliders`). Before `Prefabs` exists (a save's restore) every part stays,
  the prefab's state.
- **Door poses.** The bake prefab holds the leaves at rest (closed); vanilla's server animator snaps
  them to the end pose (`AnimatedBuildingBlock.UpdateAnimationParameters(init: true)`), so an open
  door's colliders swing with it. truth `doorposes.json` (`DoorPoseDump.cs`) records each Door
  prefab's collider chains closed, open and reversed (`Reserved1`, `canReverseOpen`); `physics:bake
  --door-poses` (`DOOR_POSES`, default `out/truth/<build>/doorposes.json`) writes each part's chain
  per state where it differs from rest into the `.door` sidecar (`library/door_poses.rs`), and
  rsf-server `base::door_colliders` instantiates a door's parts in its leaves' pose. That is the
  flags' end state after a live Open change (`OnFlagsChanged` animates), but a door restored Open
  keeps what `PostServerLoad`'s snap left after `Door.InitializeNavGate` drove the animator: the
  dump's `loadedFirst` (`navGateCacheByPrefab` miss: no other live door of the prefab, `door_colliders::nav_gate_miss`) or `loadedCached`
  (hit), states 3/4, written to the `.dorl` sidecar (`RSFDLD01`, same layout, poses only) since
  readers before it error on an unknown state in `.door`; readers now skip unknown states. 26139947 moving colliders loaded Open: first 255 closed / 22 open, cached
  183 closed / 91 open / 3 other. Door 1645 (`door.hinged.industrial_a_c`, f32 bits): vanilla's
  shut and loaded-Open leaf = ours' posed Closed chain under ours' fold, exactly; the bake's rest
  chain is not (ULPs off). Pairing is an
  exact key, never nearest: per GameObject level `(name, earlier same-named siblings, all same-named
  siblings)`, then the collider's ordinal among its GameObject's kept colliders; layer and shape must
  agree. Not sibling indices: PreProcess strips client-only siblings (triangle ladder hatch), so
  runtime indices shift; a stripped same-named sibling changes the total and leaves the part
  unpaired (no pose, rest chain). 26139947: 80 door prefabs, 79 move (`small_ramp.deployed` does
  not), 2 reversible (`small_ramp.deployed`, `door.double.hinged.bardoors`); 367 parts paired, 0
  unpaired, 0 keys with a duplicate-name level. While Busy the leaves sweep (§ Door sweeps; without
  `.dswp` they sit at the target pose). Install: `doorposes.json` → `out/truth/<build>/`, then rebake
  (`.bin`, `.bv4`, `.trig`, `.root` stay byte-identical; only `.door` / `.dorl` change).
- **Bone parts.** `BaseEntity.FindBoneID(collider.transform)` (DoStick's parent bone) is the
  collider's GameObject's `Model` bone name, else `closest`. truth `bones.json` lists per bone its
  non-trigger colliders (door_poses' key) and, on a Door, whether it sits under a closed/busy
  collider root; `physics:bake --bones` (`BONES`) pairs them by key into the `.bone` sidecar
  (`library/part_bones.rs`, RSFBON01). rsf-server `children::bone_id` matches a hit collider to a
  bone part placed as `entity::colliders` placed it (equal AABB). A door's bone with a posed part
  (`.door` chain for its state, closed too: the animator's closed pose isn't the rest pose) sits
  at that chain (`door_colliders::bone_pose`; `children::parenting::refresh_bone_poses` on a state
  change), others at bones.json's rest pose. Install: `bones.json` → `out/truth/<build>/`, then
  rebake (only `.bone` is new).
- **Door sweeps.** A flag change leaves the door's animator to Unity's frames (only init snaps).
  truth `doorsweeps.json` (`DoorSweepDump.cs`) steps it (`Animator.Update(1/30 s)`) from each
  start snap through open, close and reverse, recording moving colliders' chains per sample until
  they rest at the end snap; `physics:bake --door-sweeps` (`DOOR_SWEEPS`) writes the `.dswp`
  sidecar (`library/door_sweeps.rs`, RSFDSW01). rsf-server `door_colliders::swing`: seconds into
  the clip = clip length − (`busy_until` − now) (ReverseDoorAnimation's start included); parts and
  bones take the blended sample, re-placed every frame from `door_model::tick`. **Gaps:** the
  blend between samples (lerp / nlerp) approximates the curves; closing from a reversed open keeps
  the target pose (no sweep from there). A sweep also ends after 3 s unchanged (within 1e-6; the
  arctic garage settles a denormal off the snap) or at 630 samples (21 s; longest clip NMS_hatch 19.3 s).
  Install: `doorsweeps.json` → `out/truth/<build>/`, then rebake with `DOOR_SWEEPS` (only `.dswp` is new).
- **Reactive target poses.** `ReactiveTarget.OnFlagsChanged` turns `movableColliderRoot` to
  `movableColliderKnockedDownAngle` while On is unset. truth `targetposes.json`
  (`TargetPoseDump.cs`) records each target's colliders upright and knocked (door_poses' key);
  `physics:bake --target-poses` (`TARGET_POSES`) keeps each chain that differs from the baked one
  in the `.targ` sidecar (`library/target_poses.rs`, RSFTRG01). rsf-server
  `deployable::electric::target_colliders` re-places them on an On toggle. **Gap:**
  `movablePlayerForceTrigger` isn't toggled. Install: `targetposes.json` → `out/truth/<build>/`,
  then rebake (only `.targ` is new).
- **Magnet crane poses.** `MagnetCrane.ServerInit` sets its Animator to Fixed mode; each fixed step
  after `VehicleFixedUpdate` (`UpdateAnimator`: Arm_01, Arm_02, Yaw) it poses the arm, so the arm's
  colliders sit where the clip puts them, not at the prefab rest. truth `craneposes.json`
  (`CranePoseDump.cs`) records a fresh crane's collider chains per fixed step (`trajectory`, 128
  steps) and a 600-step run per state; `physics:bake --crane-poses` (`CRANE_POSES`) writes each
  part's chain changes, where one differs from the baked chain, to the `.crn` sidecar
  (`library/crane_poses.rs`, RSFCRN01), with the period the trajectory repeats with past step 1
  (checked against the default run's per-collider change counts; none proven: the step-1 pose).
  26139947: 38 parts paired, 1 unpaired (`fuel_storage`, constant in the trajectory); 15 posed,
  14 once at step 1 (Arm02 and Magnet subtrees), Arm02/CylinderTop02 between two chains one ulp
  apart, period 8. rsf-server `vehicle::crane_colliders`: `Vehicle::animator_steps` counts the
  fixed steps since spawn (after the vehicles' fixed updates); the parts take that step's pose and
  re-place when one changes. **Gap:** ours ports no crane input, so the state stays default;
  other states don't settle in 600 steps (clip port). Install: `craneposes.json` →
  `out/truth/<build>/`, then rebake with `CRANE_POSES` (only `.crn` is new).
- **`TerrainMargin` planes.** `PhysicsWorld::from_map` appends the 8 terrain-sized planes ringing
  the map (layer 16, y = heightmap texel (0,0)) after the library statics (`world/margin.rs`);
  the built-in Plane mesh isn't in the bundles, so it is a table read from the install's
  `unity default resources`. Single-sided: rays from below pass, as in Unity.
- **Built-in meshes.** MeshColliders on Unity's primitives (Cube, Cylinder, …) reference
  `Library/unity default resources`, outside the bundles; the bake reads that file from the
  install (`rsf_assets::builtin`, typed Mesh without type trees) and keys each by path id
  (`walk::Sources::locate_mesh`), e.g. the reactive target's board (convex Cylinder). 26139947: 24
  prefabs gain parts (monuments, mine tunnel exits, oases, `reactivetarget_deployed`).
  `--no-builtin-meshes` bakes without them.
- **Unity starting-inside rule.** A ray starting inside a collider, or a sweep starting in overlap,
  does not hit it. The terrain overlaps only where a volume meets its surface (no thickness).
- **Narrowphase.** Mesh raycasts are the PhysX 4.1 BV4 port (bit-exact; ties on the lower
  triangle ordinal reproduce the brute force through the BVH). Mesh sphere sweeps are the
  PhysX-exact port too (ORACLE.md § Sphere sweeps), as are sphere sweeps against library capsules and boxes.
  Box raycasts transcribe `Gu::raycast_box` (`rayAABBIntersect2` in the box frame, PhysX quat
  rotate, the hit point transformed back; not oracle-checked). Other primitives are analytic; convex sweeps and overlaps use a generic f32 GJK (not
  PhysX-exact).
- **RigidSim ID pool.** Every actor, static or dynamic, draws its ID from one per-scene tracker
  (`Sc::Scene::mRigidIDTracker`; `Sc::RigidSim` ctor/dtor). A released ID waits in
  `mPendingReleasedIDs` until `postReportsCleanup` at the end of the next simulate, then
  `Cm::IDPool::freeID` shrinks the counter if it was the top ID, else pushes it on `mFreeIDs`;
  `getNewID` pops `mFreeIDs` (LIFO) before taking a fresh one. A dynamic pair's body order (higher ID
  is actor 0) therefore depends on every actor created and destroyed since boot, statics included.
- **Uninitialized PCM edge flags (known vanilla behaviour, not reproduced).** In
  `generatedPolyContacts` (GuPCMTriangleContactGen.cpp:877, PCM box/convex vs mesh and
  heightfield), `points1In0Penetration[3]` is set only on penetration and read by the segment loop,
  so a stale byte makes an edge produce segment contacts it otherwise would skip. In Unity
  (UnityPlayer.so 26139947: function 0x210aa50, slot `rbp-0x3f`, never initialized) the bytes are
  leftover floats from another function's frame. They are not the previous call's flags (9 of 232
  calls matched). A gdb run of a box-and-car drop on vanilla (320 frames) measured
  236 calls, all with nonzero stale bytes, and 140 of 708 edges flipped. The same boot gave
  identical per-frame hashes and saves with and without gdb, so the garbage is deterministic, but
  it depends on what ran before at that stack depth.
  - **Writers.** A write-watchpoint run showed the slot sits at 10+ different stack depths,
    including on a worker thread. The last writer varies by caller:
    - Via 0x2109296, about 90% of calls: 0x21096b0's local edge-vector array (`movaps` at
      0x21097a1/…be), so the bytes are float bytes from an earlier triangle's edge.
    - Via 0x210bf0b: the previous call's own flags, or a byte store at 0x20f9c87.
  - **Scheduling.** Vanilla's own call count and thread split varied between runs (236 vs 248
    calls), with identical hashes. So the stale bytes depend on scheduling, yet they did not change
    outcomes there; the extra segment contacts are probably mostly reduced away.
  - **Ours.** Ours zero-initializes the array (build.rs `BP_PATCH`), which is deterministic,
    though not exact. Modeling the bytes was rejected because the writers vary by path. Without
    the zero-init, results drifted with heap/stack layout (A/A′/fill runs).
