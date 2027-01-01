# rsf-physics — native oracle, pruner order, static tree bounds

Part of docs/physics/PHYSICS.md. Vanilla-probe results and sphere sweeps: ORACLE.md.

## Native oracle (`tools/unity-native/physx_oracle.c`)

UnityPlayer.so is stripped but its PhysX functions are plain C++: dlopen it and call one by offset
(no engine init needed). Find a function by its constants and call graph: `.eh_frame` FDEs give
function ranges (`readelf --debug-dump=frames`), rip-relative loads name the f32 literals (e.g.
`intersectRayCapsuleInternal` = the only function loading 1e-3, −1e-3, 1e-6 and 1 − ε together;
its 0x2038880 wrapper is `intersectRayCapsule`; the function calling that four times in a row is
`sweepCapsuleCapsule`, 0x2113ce0; its first capsule is the shape, the second the swept sphere).
Offsets are per build. `rsf-physics probe --cast "<hex>"` runs one cast on ours, `--batch
<probes.bin>` every probe of a set with the hit capsule's segment.

Live shapes: `PxShapes.cs` finds the NpShape in the native Collider (the pointer whose
`mActor` passes `PxIds.SimOf`) and appends its words and the StaticCore's to each `.caps` line
(`nx <slot> shape <80 words> core <24 words>`): shape-local pose at words 28–34, geometry type /
radius / halfHeight at 38–40; the actor's body2World q at core words 4–7, p at 8–10.

**Terrain: ported, bit-exact** (2026-11-11). `terrain/heightfield/physx/` transcribes the whole
`PxScene::sweep` path for a sphere against the TerrainCollider:
- the PxHeightField as Unity builds it (research/physx-spike.md § Facts): rows along x, tess bit
  set, heightScale `SIZE_Y/32766`, samples = the `.map` "terrain" shorts;
- the scene layer (`GeomQueryAny::geomHit`): the sweep clipped to `tfar` of the combined bounds
  (height bounds include 0, as Unity's field: terrain sweeps vs vanilla below),
  and past `tnear > 10` the heightfield moved back along the ray by `tnear − 10`, added back after;
- `sweepCapsule_HeightFieldGeom`: the zero-length capsule falls to `sweepSphereTriangles`. Each
  batch of ≤ 64 triangles from `traceSegment<…, false, true>` (`trace.rs`, the inflated DDA)
  sweeps from scratch with the full distance, and a later batch wins a tie (`<=`).

Oracle: `rsf-physx`'s `hf-sweep-check` runs random sweeps over the 26139947 map through PhysX
4.1.2 from source and through ours (r 0.05–5, down/oblique/near-horizontal/any, up to 200 m):
100,000 queries, 0 differences in hit/miss, distance, point, normal or face, raw and through
`World::spherecast`. It needs the Ray's managed normalisation (`World::cast`) fed to PhysX too.

**Terrain sweeps vs vanilla: exact** (2026-11-13). Vanilla answers 4,002 terrain probes
(out/events14/hf/{probes,answers}.bin; down r 5 / 195 m like `GetAppropriatePosition`, plus oblique
r 0.05–5; probes 0 and 1 are the strafe check's casts; `rsf-physics compare` reads them):
3,505 of 3,510 terrain hits bit-exact (51.2 % before). Causes:
- **Bounds.** The live `Gu::HeightField` (tools/truth `PxTerrain`: the oracle's `.terrain` line and
  `.samples`) has `mModifyCount` 1 and height bounds [0, 18053]: Unity creates the field flat and
  fills it with `modifySamples(…, shrinkBounds = false)`, so the bounds keep 0. The clip's
  `tnear > 10` shift (and its rounding) follows from them. Samples, tess bits (all set),
  heightScale `1000/32766` and pose (−500)³ equal ours; no holes.
- **Shrunk distance.** PhysX hands each shape the distance an earlier blocking hit shrank, and
  the heightfield sweep's result depends on it: the visit order is the static pruner's tree order
  (§ Pruner order). With vanilla's tree all 3,510 terrain hits are exact (14, 794, 2506, 3146,
  3678 were 1–3 cm off with terrain-first).
- **`new Ray` twice.** `compare` normalises like `PhysicsOracle` (ray, then the query).

Native oracle: `rsf-physics terrain-sweep-check --oracle out/unity-native/physx_oracle --samples
<answers.samples> --terrain <answers.terrain> --map <map> [--probes P | --n N]` (the `hf` line:
UnityPlayer.so's `sweepCapsule_HeightFieldGeom` = 0x209df60, registered at runtime by
0x203d2e0 from GOT 0x222e610; the table's slot 6 is the "unregistered" stub) over the live
heightfield words with our sample copy, fed the scene layer's shifted pose and clipped distance:
100,000 random sweeps and the 4,002 probes, 0 differences in hit/miss, distance, point, normal
or face. `hf-sweep-check` (source PhysX) builds its field the same flat-then-modify way.

**Terrain rays: ported, bit-exact** (2026-11-12). `terrain/heightfield/physx/ray.rs` transcribes
`raycast_heightField` (the 1.01-inflated local bounds and `rayAABBIntersect2` pretest, the
`GU_RAY_SURFACE_OFFSET` far-start offset and clipped length) and `traceSegment<_, false, false>`
(per cell, both triangles in (u, h, v) space, `intersectRayTriangle` enlarged 1e-4, back faces
culled, the nearer of the two); the callback's distance is the shape-space hit projected on the
unnormalised local ray, the point `pose + hit`, the normal `getNormalAtShapePoint`. Oracle
`hf-sweep-check --rays`: 20,000 rays, 8,093 hits, 0 differences in hit/miss, distance, point or
normal. UnityPlayer's own function (0x2037300, the `hr` line; `rsf-physics terrain-ray-check --oracle
<physx_oracle> --map <map> --field <stem>`, which writes the oracle's field from the map): 1,000,000 rays,
708,789 hits, 0 differ. The ray's length changes the rounding of the hit (the walk normalises `dir · length`),
so the colliders tested before the terrain matter: see § Pruner order. The heli strafe check's `RefreshTargetPosition` ground point matches vanilla's bits
(x 130.0000153, from `(x / rowScale) · rowScale`).

**Box sphere sweeps: ported, bit-exact** (2026-11-13). `narrow::sphere_box` transcribes
`sweepCapsule_BoxGeom` with the sphere as a zero-length `CapsuleV` (sweep margin 0, inflation =
radius): `gjkRaycastPenetration` → `gjkRaycast` over `LocalConvex<CapsuleV>`/`LocalConvex<BoxV>`,
the SSE `Ps::aos` maths without FMA (`narrow/aos.rs`: pairwise `V3Dot`, `a / sqrt` normalise,
`QuatRotate*`), the simplex steps of `GuGJKSimplex` (`narrow/simplex.rs`: segment, triangle with
the barycentric fallback, tetrahedron with `PointOutsideOfPlane4`). The scene layer clips against
`computeBounds`' `mat33_padded` extents as for capsules. A static box's actor carries the whole
pose like a static capsule's (`TransformPoint(center)`, `quat_normalized_seq`): on out/events13/caps
that took shared hits from 91.16 to 91.96 % bit-exact. Entity and body boxes keep their pose.
Oracle: `rsf-physics box-sweep-check --oracle out/unity-native/physx_oracle [--n N]` (the `bx`
line, `sweepCapsule_BoxGeom` = 0x203a660 from the capsule sweep table at reloc 0x2249468):
20,000 random boxes and sweeps (¼ axis-aligned, ¼ straight down), 13,093 hits, 0 differences in
hit/miss, distance, point or normal. The oracle's distance-0 initial overlaps are skipped
(Unity's starting-inside rule drops them).

**Convex queries: ported, bit-exact** (2027-01-01; `mesh/convex_query.rs`, `narrow/px_gjk.rs`). `gjkRaycast` and `gjk`
over PhysX's capsule, box and hull supports, the hull as the `.hull` sidecar has it. Oracle: `rsf-physx
convex-query-check --install <server> --library <colliders5.bin> --answers <ORACLE=convex dump> [--n N]`: random spheres,
capsules and boxes at every cooked hull, at the poses and scales vanilla placed it with. UnityPlayer.so's own functions
(sweep tables 0x2249468 capsule, 0x22494d8 box; overlap table 0x22492a0, seven geometry types a row; closest points: PhysX
from source) agree in every bit, and `PxScene::sweep` from source with the clipped sweep but for the sign of a zero in
the normal. The same sweep with another length can stop elsewhere, on a few large hulls by decimetres, so the
clip is part of the answer. A box stops up to its sweep margin early. Through `PhysicsWorld` a box can miss an overlap
whose bounds lie a tenth of a millimetre apart: `NodeTest`'s TODO, not the GJK. TODO(exact): the pose Unity gives a slanted query capsule.

**Rigidbody forces: Unity layer ported, bit-exact** (`rigid.rs`, 2026-11-24). `explosion_force` /
`force_at_position` transcribe UnityPlayer.so's AddExplosionForce (0xda7b60) and AddForceAtPosition
(0xda8150) up to the PhysX addForce/addTorque calls, over a closest-point query passed in. Oracle:
`rsf-physics force-check --oracle <physx_oracle>` (the `ef` line runs vanilla's own functions over a fake
physics dispatch): 100,000 calls, 0 differences. PhysX's side is open: research/vehicles/car-sim.md.

**ClosestPointOnBounds: ported, bit-exact** (`rigid/closest.rs`, `rigid/bounds.rs`, 2026-11-24). The dispatch's
Rigidbody slot 0x28 (0x15b18e0): per shape (getShapes order), actor × shape-local pose, `getWorldBounds`
(0x2021870: `Gu::computeBounds` under MXCSR 0x9fc0, FTZ/DAZ, transcribed per op), Unity's AABB nearest
point, a strictly smaller squared distance wins; no shapes: the world COM. Sphere, capsule, box and convex
(tight and padded, identity mesh scale; a scaled convex is `None`, TODO(exact)). Oracle: `rsf-physics
closest-check --oracle <physx_oracle>` (the `cp` line runs 0x15b18e0 over fake PxRigidActor/PxShape vtables,
tools/unity-native/oracle_rigid.c): 2 × 100,000 bodies of 0–11 shapes, 0 differences; with the flushing
removed 3,615 differ (the near-origin cases).

## Pruner order (`world/pruner/`, 2026-11-13)

Unity's statics go in PhysX-Custom's `BVHPruner` (type 3, a box2d v3 tree; research/physx-pruner.md);
casts walk it before the dynamic pruner. Ours does not rebuild the tree: tools/truth `PxPruner.cs`
(`RSF_PRUNER_OUT`) dumps vanilla's live one (nodes with their f32 boxes, leaf → Collider), and
`PhysicsWorld::set_static_tree` matches leaves to our statics by kind, layer and box centre (m2:
8,770 of 12,457 leaves; entity-owned and trigger leaves are skipped, our unmatched statics are
walked after the tree). `World::cast` then visits terrain and statics in `BVHPruner::sweep` /
`raycast` order (`walk.rs`: stack DFS, nearer child centre along the ray first, popped nodes
re-tested against the shrunk distance), then the dynamics. Without a dump the terrain goes first.
- Data: `pruner.<size>.<seed>.txt` beside the collider library (`physics::tree_path`), from
  `task physics:pruner` (vanilla booted on the m2 save, as the event checks are). A file from
  another world (under half its leaves match) is dropped. Only m2 has one; bigmap keeps
  terrain-first.
- Entity colliders off a Rigidbody join the tree (`pruner/entities.rs`, BVHPruner slots 0/1/3): one the
  capture held (a solid entity leaf of its kind and layer whose box fits, as statics match) takes that
  leaf, any other is a CreateProxy; removal is DestroyProxy, a bounds change MoveProxy. Casts then visit
  them in tree order among the statics. Each `DynamicSet` holds its own copy of the dumped tree
  (`clear_dynamics` starts from the dump). TODO(exact): the dump holds the capture's entities.
- Native oracle: `rsf-physics pruner-check --oracle <physx_oracle> --pruner <dump>` runs
  UnityPlayer.so's own `sweep` (0x1f91e00) / `raycast` (0x1f92450) on a fake pruner over the dumped
  nodes (`ts`/`tr` lines) with a callback that shrinks the distance on a third of the leaves:
  100,000 queries on each of two dumps, 0 differences in visit order or final distance.
- Tree edits (`pruner_b2`): the b2 tree's CreateProxy / DestroyProxy / MoveProxy
  (b2InsertLeaf, b2FindBestSibling, b2RotateNodes, b2RemoveLeaf, pool growth). Oracle: `rsf-physics
  b2-check --oracle <physx_oracle>` runs UnityPlayer.so's own functions on one native tree (`b*` lines,
  allocating through a fake PxFoundation) with the same random ops and compares each proxy and a hash of
  the whole node array: 2.1M ops, 0 differences (research/physics/query-order.md § Static b2 tree).
- hf probes (out/events17/hf, fresh answers and tree from one boot): terrain 100 % exact; one
  `other` probe (3034, a box hit 1 ulp off: its reach comes from a mesh visited first) moves the
  other way. `probe --cast … --pruner <dump>` prints each narrow-phase visit with its reach.
- Dynamic pruner (`world/dynamic/bodies.rs`, `pruner_aabb`): entity colliders on a Rigidbody
  (`add_dynamic_body`; rsf-server `entity::collider_bodies`: components.json root `Rigidbody`, or a
  `BodyChild` of one) sit in PhysX's `AABBPruner`. `set_dynamic_geom` = `markForUpdate`, every query
  (`count_query`) flushes it, `dynamic_after_sync` runs once per fixed step (`physics::after_sync_steps`).
  Overlaps and `overlap_owners_ordered` (Vis.Entities/Vis.Buffer) list non-body dynamics first, then
  bodies in the pruner's overlap order. With the world's tree the non-body ones come in BVHPruner's
  overlap order (child1-first preorder, `StaticTree::overlap_key`), else slot order. Statics aren't
  interleaved with them as vanilla's walk would (TODO(exact)).
  `AabbPruner::cast` ports the pruner's raycast/sweep walk (node boxes + PhysX's refit staging; oracle
  `pruner-order-check --casts`, research/physics/query-order.md § Dynamic ray walk); raycasts and sphere casts
  meet body colliders in its order (`DynamicSet::cast_bodies`), after the entity colliders off a body.
  Open (TODO(exact)): shape bounds, child-node Rigidbodies, per-step move/sync
  interleaving, the boot-time pruner state. Details: research/physics/query-order.md.

## Static tree bounds (`math/px_bounds.rs`, 2026-11-26)

An entity collider's leaf in the static tree is `Gu::computeBounds(geom, pose, 0, NULL, 1.01)`
(UnityPlayer.so 26139947 0x201ec50; `SQ_PRUNER_INFLATION`, rodata 0x160548), on create and after a
transform sync alike. `Collider::px` carries the shape it bounds (`library::place::px_shape`): the
static-actor pose (`TransformPoint(center)`, `quat_normalized_seq`; ORACLE.md § Sphere sweeps, capsules), a box's
half extents from the engine lossyScale, not the chain's scale product. A triangle mesh bounds its cooked
local AABB (`TriMesh::local_bounds`) under `PxMeshScale(lossyScale)`; a convex is `eTIGHT_BOUNDS` (the
vertices rotated and scaled, min / max). TODO(exact): a convex's cooked hull is its source vertices here
(the 255-vertex limit). Without `px` (a collider not placed from the library) the leaf is the AABB
inflated as `Sq::inflateBounds`; `EntityStats::aabb_proxies` / `aabb_moves` count those.
- Native: `rsf-physics bounds-check --oracle <physx_oracle>` (`cb` lines; `cm` lines over fake
  ConvexMesh / TriangleMesh objects): 200,000 random spheres, capsules, boxes, meshes and convexes (tight,
  padded, scaled) at 1 and 1.01, 0 differ; 1,200 saved as tests/data/px_bounds.txt (tests/px_bounds.rs).
- Vanilla: tools/truth `ColliderPoseOracle` (`ORACLE=collpose tools/physics-oracle.sh`; a probe line with a
  second pose moves the root and raycasts, which flushes the pruner) and `rsf-physics collpose-check`:
  14 prefabs × 3 poses, transforms 209/209, created leaves 209/209 (the old AABB path 70/209), moved
  207/209. The two misses: the mortar's capsules #0 and #3 after one move, 1–2 ulps (TODO(exact)).
- Not the transform-sync path: BVHPruner slot 3 (0x1f90d10, `(max − min) · 0.005` widening) matched
  56/197 moved leaves; a static's move goes through the SQ manager's 1.01 bounds.
