# rsf-physics — vanilla oracle results

Part of docs/physics/PHYSICS.md (API, pipeline; oracle commands under § Pipeline). Native-function oracles,
pruner order and static tree bounds: NATIVE-ORACLE.md.

## Linux oracle (2026-11-04, build 26139947, map 1000/12345)

26,000 probes (20,000 `sample` + 6,000 `--siege`), vanilla on the Linux player. A fresh Linux
bake is byte-identical to the checked colliders.bin. Hit/miss 97.31 % agree; shared hits 97.95 %
within 1 cm, 10.94 % bit-exact (4.18 % before lossyScale); `GetHeight` 100 %, `GetNormal` 99.94 %.

| bucket (vanilla hit) | exact % before → after lossyScale |
|---|---|
| ray, mesh/primitive | 18.65 → 87.92 (≤4 ulp 88.66) |
| ray, terrain | 0.45 (1 cm: 100) |
| sweep r 0.05 / 0.2 / 0.5, terrain | 1.85 / 2.31 / 15.10 |
| sweep r 0.05 / 0.2 / 0.5, other | 1.82 / 4.72 / 1.32 |

Raycast golden: `tests/golden_raycast.rs` replays a 25675327 `Collider.Raycast` trace (112,275 casts, 0
differences; skips without `RSF_RAYCAST_TRACE`). Unit tests: `cargo test -p rsf-physics`.

## Sphere sweeps (siege `MoveMountAnchor`, mortar `DoMovement`)

**Meshes (non-convex): ported, bit-exact** (2026-11-12). `mesh::sweep_sphere_scene` is the scene
layer (`GeomQueryAny::geomHit` clip, as for terrain in NATIVE-ORACLE.md) around `mesh::sweep_sphere_physx`, which
transcribes `sweepCapsule_MeshGeom_BV4`:
- bitwise unit scale: BV4's sphere path (`setupWorldMatrix`, `triSphereSweep`/`keepTriangle`,
  `computeImpactDataT` in world space);
- any other scale, including a `lossyScale` a few ulps off 1: the callback path
  (`mesh/sweep_scaled.rs`: `computeSweepData`'s mesh-space box sweep, world triangles through
  `pose * scale`, `sweepSphereTriangle`, the stab distance shrunk by `distCoef`).
- Order matters (ties, `keepTriangle`'s epsilon): both walk PhysX's cooked BV4 tree
  (`mesh/bv4.rs`, quantized swizzled nodes, `BV4_SLABS_SORT` ordered traversal with
  `_mm_rcp_ps`). The trees come from cooking each library mesh through PhysX 4.1.2 as Unity does:
  `task physics:bv4` → `colliders5.bv4` beside `colliders5.bin` (`ColliderLibrary::load`
  attaches it; meshes keyed by vertex/index hash). Without it (25675327 data) sweeps fall back to
  index order over our own BVH, which is not exact on ties.
- World bounds (the clip) use `Gu::computeBounds`' SSE `QuatGetMat33V` diagonal
  (`math::physx::mat33_padded`) over the cooked local bounds; vertices use scalar `PxMat33`.
- Static poses are normalised with the magnitude summed in order (`math::physx::quat_normalized_seq`), as the
  source-built PhysX does: of the 130 mesh colliders of the 1000.12345 map where a pairwise sum gives other bits,
  87 have a box in vanilla's pruner tree that only the sequential one gives, none one only the pairwise gives.
- A sphere overlap first passes the pruner's own sphere test on the collider's box (`pruner/node_test.rs`), which can
  drop a flat mesh the sphere just touches. `OVERLAP=1` measures `PhysicsWorld::overlap` over the dumped tree.

Oracle: `rsf-physx`'s `mesh-sweep-check [--parts P --n N]` (`UNIT=1` for unit-scale meshes)
sweeps random spheres at World-layer meshes of the 26139947 map through PhysX 4.1.2 and ours:
21,600 scaled + 13,600 unit queries, 0 differences in hit/miss, distance, point or normal (face
indices are post-cook, not compared).
`tests/golden_sweep.rs` pins one case per contact kind plus a vanilla anchor cast (s12).

**Convex cooking: oracle, bit-exact** (2026-12-02). Vanilla's cooked hulls are truth `convexhulls.json`
(TRUTH-EXTRACTOR.md); `rsf-physx convex-cook --hulls <it> [--search]` cooks each source mesh through PhysX
4.1.2 with PhysX's default convex setup (no PxConvexFlags beyond eCOMPUTE_CONVEX; UnityPlayer.so links the
same 4.1.2 source as "PhysX-Custom") and compares every hull word (AABB, COM, edges, internal, vertices,
polygons, vertexData8, getMassInformation): Module_FuelTank_COL equal, trike_body_COL but for `aabb` and
`internal`; `--search` rules out eQUANTIZE_INPUT,
eFAST_INERTIA_COMPUTATION and eSHIFT_VERTICES. It then runs `rigid::body` setMassAndUpdateInertia over three
vanilla cars' shapes with the cooked hull in place: inverse mass/inertia, mass frame and the Rigidbody reads
equal. Vectors in data/vectors/server/hurt-crude captured before 2026-12-02 hold the hull's first
HullPolygonData words as its vertices (a tap `PxShapes.Record` bug); their getMassInformation words are right.
Every MeshCollider of the install has the same `m_CookingOptions` (30, Unity's default), so one setup cooks them all. Some
convex meshes ship cooked (`Mesh.m_BakedConvexCollisionMesh`, PhysX's stream, `library/shipped_hulls.rs`; trike_body_COL
is one). `hull-bake` takes those as they are and cooks the rest into the `.hull` sidecar (PHYSICS.md); it prints how
the shipped ones differ from our cooking of their meshes: `aabb` and `internal` in some, nothing else. The sidecar
leaves `aabb` out. The hill-climbing tables of its hulls over 32 vertices (`BigConvexRawData`) are not in vanilla's
dump: inferred from the same cooker. `rsf-physx hull-check` compares all of it with a running vanilla: `ORACLE=convex
tools/physics-oracle.sh` dumps the cooked hulls, `Collider.Raycast` and `Physics.Raycast` at placed convex colliders.
On map 2000.2026 it reaches most of the sidecar's hulls, every one equal in every word; the 58 it does not reach
(monuments not on that map, and stage, trigger and sleeping parts) are inferred from the same cooker and options.
Distance and point at static colliders are bit-equal; the normal can differ in the sign of a zero.

**Static capsules: ported, bit-exact** (2026-11-13; `narrow::sphere_capsule`, `sweepCapsuleCapsule`
with the sphere as a zero-length capsule). Read off the live PxShapes (`PxShapes.cs`, the
oracle's `.caps` ` nx` words): a static collider's PxShape has the identity local pose and its
PxRigidStatic carries the whole pose:
- p = `TransformPoint(center)` through the hierarchy (`transform_point_native` per level, the
  centre as an extra child), not `position + rotation·(center·lossyScale)`;
- q = `((x²+y²)+z²)+w²`-normalised (`physx::quat_normalized_seq`) `rotation × turn`, turn Y =
  −90° about Z `(0,0,−½√2,½√2)`, Z = +90° about Y `(0,½√2,0,½√2)`; p0 = `p + basis0(q)·hh`;
- radius = r·max(across lossyScale), hh = `max(height·along·0.5 − radius, 5e-6)`.

Fit on 3,041 oracle hits (`sample --capsules-far` probes, out/events13/caps): pose 3,034,
radius/hh 2,972, distances 3,034 exact (no hit capsule sits on a mirrored chain). **Map-nested
entities** (`library/reroot.rs`): `BaseEntity.SpawnAsMapEntity` detaches the first `BaseEntity`
GameObject below a map placement's root, so its colliders hang off a new root at its world
position and store-normalised world rotation, localScale = the old lossyScale, and Unity derives
lossyScale again (`sentry.bandit.static`: 1+4 ulp, the monument chain gives 1+2). The bake marks
each part's level (`RERT` section; a bake without it reroots nothing). On all 7,009 oracle hits:
15 more exact, 1 worse (`PressButton (2)/big_button`, 1 ulp, open); the heli
pole cast is exact (17.661425). `probe --batch` casts as the oracle does, through `new Ray`: the
managed normalisation runs once more there (`PhysicsScene.SphereCast` normalises `direction /
magnitude`; `Raycast` normalises and builds a `Ray` again). Without it 173 of these differ.

**Entity capsules and capsules on a Rigidbody** (`place::Form::Entity` / `Body`; the static form
is for map statics, owner 0) keep the earlier model. The static form on the guns' tubes broke
their layer-0/13 tie and the anchor snap (regress estvel-tickdt lost 14 exact `MoveMountAnchor`
calls, proj2-anchortie 544 probes); a live readout of an entity's collider would settle which
pose Unity writes there. Axis =
`getBasisVector0(quat_normalized(world q) × turn)`, turn Y: +90° about Z, Z: −90° about Y, ends
`center ∓ axis·halfHeight`. The scale is frozen at the
time the collider was created. PhysX keeps the geometry's scale from collider creation, so a gun's
capsule scale comes from its spawn pose (`Gun::spawn_pose`, `body::place`), not from its current
pose. The mortar tube's spawn `lossyScale` is (1, 1+2 ulp, 1+2 ulp). Its current lossyScale
drifts by up to 10 ulps as the gun turns. Oracle: `ORACLE=mortar tools/physics-oracle.sh`
(`MortarOracle.cs`). On 754 tube hits, 718 are exact in distance, point and normal; the rest have
no single scale that fits. Unscaled, only 83 were exact.

**Exact ties** (nearest hit): two dynamic parts of one entity at the same distance resolve to the
later-added part once both have moved (`DynamicSet` `moved`: bounds changed since insertion), else
to the earlier. Fitted on the mortar anchor sweep (hunt-12 s4, 586 ties between its layer-13 and
layer-0 tube capsules: 582 later part after a turn, 3 earlier on a gun's first sweep before any
turn, 1 unexplained; s19 has one first sweep that went to the later part); ties between
entities or with statics keep the first hit, PhysX's pruner order there is unknown.

The fit stands in for the static pruner's move order. A transform sync (the next query under
`autoSyncTransforms`, or the step) runs BVHPruner `updateObjectsAndInflateBounds` (0x1f90d10): every
dirty collider's bounds, then one MoveProxy (remove + insert) each, in collider creation order, not
hierarchy or transform-set order (`tools/truth/src/MoveOrderOracle.cs`, `ORACLE=moveorder`; the
mortar's capsules under `RSF_MORTAR_TREE=1` agree). The last re-inserted is its sibling's child2,
and the sweep takes child2 first when the two centres tie along the direction (`walk.rs`), so `<=`
gives the earlier-created part. `statics::flush_static_moves` ports it. TODO(exact): the order is
the pool's, which a swap-remove may change; a prefab's colliders are created in
`GetComponentsInChildren` order, ours in the reversed-sibling walk order (`walk_prefab`).

Every library capsule takes this path (`Geom::Capsule { physx: Some(_) }`). Hand-built capsules
keep the analytic ray-vs-inflated-capsule: the player (`entity/colliders.rs`) and a gun's rider
(`ballista/collider.rs`). Library capsules keep PhysX's shape pose (`shape::PxSegment`: centre and
`basis0 · halfHeight`), and their sweeps run the scene layer (`sweep_sphere_capsule_scene`): the
capsule's `computeBounds` clip, and past `tnear > 10` the pose moved back along the sweep before
`getCapsuleSegment` (as for terrain and meshes). The sweep maths itself was never the gap: the
native oracle runs UnityPlayer.so's own `sweepCapsuleCapsule` bit-equal to ours on the same inputs.

## Dropped bodies (2026-11-04, build 26139947, botfarm hunt-3)

Vanilla's dropped items, bags and corpses are PhysX rigidbodies; ours are `item_physics` spheres
(docs/server/METABOLISM.md § Dropped items). Measured how far apart they land:

- Oracle `tests/item_physics_hunt.rs` (ignored; vanilla's `Item.Drop` launch bits from hunt-3
  probes, tap `EntityPosition`s, first `PhysImpact` signal), 298 items: free-flight error p50
  10 cm / p90 57 cm (vanilla tumbles and its collider is the item mesh, ours a 0.1 m sphere);
  first contact on vanilla's step for 59/257, ours mostly 1–3 steps later (speculative CCD
  reports contact a step early, the mesh is bigger than the sphere); rest error p50 33 / p90 92 cm
  (rolling/tumbling after contact, other bodies in the pile).
- End-save statediff over 13 hunt-3 windows, pos cm p50/p90:
  - corpse, fresh: 91/120 before, 54/138 after. It used to stay at the spawn pose; now it
    falls as an r 0.14 sphere launched at the mean (0, 1, 0). The p90 tail is the horizontal
    `Range(-1,1)` launch, drawn unrecorded in `BasePlayer.Die`.
  - backpack, fresh: 15/35 before, 7.5/34 after (r 0.304 at +0.257, from rest).
  - item, fresh: 50/198, unchanged. Most of it is launch direction. Vanilla keeps
    `lastReceivedTick` across a reconnect, so a bot that never aims keeps its previous session's
    aim, and its unaimed `ItemCmd` drop leaves along the saved `modelState.lookDir` (hunt-3 s35).
    Our tick baseline now outlives the session too (`persist::sleeper::on_disconnected`). View
    angles stay raw and off the player's rotation (`entity/tick.rs`), so they cost no regress
    `too_far` rejections.
- Loaded bodies (start-save, ~12k of the cluster's fields): ours keeps them asleep where the save
  put them. Vanilla's pile at the bot spawns wakes up on each new drop, so they creep mm–cm (p50
  0.3–0.5 cm, p90 17–25 cm). The `PhysImpact` `signalfromserverex` signals the replays miss come
  from those same jostles. **Not reachable**: a save holds no velocities, sleep counters or
  contact caches, and rsf-physics has no PhysX solver.
- Not bit-exact even when fresh, for three reasons. Ours never rotates (no angular velocity,
  so rot is off by up to 180°). Ours has no body–body contacts. And the noise draws are
  unrecorded: `Vector3Ex.Range` noise in `GetDropVelocity` needs RandTap sites a new capture records.
- Recommendation: botfarm piles every death at two spawn points. Spreading the bots out, or
  clearing corpses between windows, would take most of the loaded drift out of the diffs.

## Open questions

- Missing geometry: runtime-enabled monument meshes (underwater-lab hatch tubes, oil-rig tubes, harbor barbed
  wire); `scene-diff` lists them.
- Terrain hits differ by >1 cm on 24 probes: PhysX heightfield cell diagonal and i16 quantisation
  are modelled (diagonal (x,z)–(x+1,z+1)), not transcribed.
- Mesh rays 87.92 % bit-exact on Linux (§ Linux oracle). The rest are probably the shape-local
  pose PhysX holds for child colliders.
- `WaterSystem.Trace` (water bit in `GamePhysics::trace_all_unordered`, `water.rs`): the calm-sea
  plane at `OceanLevel` 0 on Ocean | Oceanside topology only; waves (`OceanSimulation` spectra) are
  not simulated — matched vanilla's mortar-shell sea impacts (hunt-11 s4).
- Not modelled: water ignore volumes, deep sea, `ValidBounds.worldBounds` (pass `outer_bounds`),
  entities nested in monument prefabs (may double up with W1's `.sav` entities).
- The staging boot uploads the map to Facepunch's map cache, as every vanilla boot does.
- WheelCollider grounding: the attack heli's wheels go ungrounded ~18 frames after its driver
  leaves (no `Reserved7`), so vanilla's `SetDefaultInputState` sets throttle −1; ours stays
  grounded (`task vehicles4:world`, `ah.engines` h= first field from f658). The pedal bike's
  `CarPhysics.IsGrounded` drops for ~6 frames mid-sprint, ending `IsSprinting` (`Reserved9`);
  ours' bikes are always grounded (`task vehicles2:world`, `pb.flags`/`pb.engines` k= from f242).
  Both wait on the PhysX link.
- Linecast hit points: MLRS `TrueHitPos` (`Ballistics.TryGetPhysicsProjectileHitPos`'s
  `hitInfo.point`) is 1 ulp off in y and z (`task mlrs:world`, `ml.pendingFuel` m= fields 5–6).
  Waits on the PhysX link.
