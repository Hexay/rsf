# rsf-physics — server physics queries

M2 workstream W3: our own query engine — no rigid bodies. Terrain heightfield,
static prefab colliders in a BVH, dynamic entity colliders in a hash grid, Unity layer masks.

## API (`crates/rsf-physics`)

| Item | What |
|---|---|
| `PhysicsWorld::from_map(&Map, &ColliderLibrary)` | terrain + every `.map` placement's colliders (World.cs:529) |
| `raycast` / `raycast_all` | `Physics.Raycast(All)`; direction normalised as `new Ray` does |
| `raycast_backfaces` | `raycast` under `queriesHitBackfaces`: non-convex meshes hit on either side (`intersectRayTriangle<false>`), normal = the face's own (along the ray on a back face); `AntiHack.IsInsideMesh` |
| `spherecast` / `spherecast_all` | `Physics.SphereCast(All)` |
| `box_cast` / `box_cast_all` | `Physics.BoxCast(All)`: meshes by PhysX's SAT `triBoxSweepTestBoxSpace` (back faces culled, shrinking reach); boxes, spheres, capsules, hulls, heightfield triangles by GJK advancement (~1e-5, not bit-exact); a collider overlapped at the start is not reported |
| `overlap(&Volume)`, `check(&Volume)`, `check_sphere/capsule/box` | `Physics.Overlap*` / `Check*` |
| `add_dynamic` / `set_dynamic_geom` / `remove_dynamic` | entity colliders (resource nodes, player capsules); generational handles |
| `ColliderLibrary::instantiate(prefab, pos, rot, scale, owner, &mut out)` | a prefab's colliders at an entity's transform, for `add_dynamic` |
| `terrain_height` / `terrain_normal` | `TerrainHeightMap.GetHeight/GetNormal` ports |
| `game::GamePhysics` | `Trace`, `TraceAllUnordered`, `Verify`, `LineOfSight(Radius)`, `CheckSphere/Capsule`, `HandleIgnoreCollision`, `TestOuterBounds` (GamePhysics.cs:795–1429) |
| `vanilla::{Obb, distance2}` | Rust.Global `OBB` (managed, Mono-wide) and `GJK.Distance2` (Burst f32) |
| `layers::{layer, mask}` | Unity layer indices and `Rust.Layers` masks verbatim |

`PhysicsWorld` is `Send + Sync`: queries take `&self`; dynamic edits take a short `RwLock` write.
`QueryFilter { mask, ignore_owner }` — `ignore_owner` is `GamePhysics.Verify`'s `ignoreEntity`.
Trigger colliders sit in their own set, seen only by a filter with `hit_triggers` (§ Semantics,
Triggers); terrain-ignore volumes and Prevent_Building colliders also keep their side lists.

## Pipeline

```
rsf-physics bake --install C:\rust-builds\staging-26139947 --map out/m2-26139947/proceduralmap.1000.12345.289.map \
    --stringpool out/truth/26139947/stringpool.json --out out/physics/26139947/colliders5.bin \
    --scene <map>=out/physics/26139947/scene.<size>.<seed>.txt …  # task physics:bake (after physics:scene)
rsf-physics bench --map <map> --library out/physics/26139947/colliders5.bin
rsf-physics sample --map <map> --library <bin> --out probes.bin
pwsh tools/physics-oracle.ps1 -Probes probes.bin -Answers answers.bin   # boots staging (background)
SERVER_DIR=<install clone> tools/physics-oracle.sh probes.bin answers.bin   # Linux, under out/.vanilla.lock
rsf-physics compare --map <map> --library <bin> --probes probes.bin --answers answers.bin [--dump d.tsv]
```

`sample --siege` adds the siege-weapon sweeps (mask 1503731969: r 0.05 down 2 m, r 0.5 down 1 m,
r 0.05 level); `sample --capsules` sweeps aimed at static capsules (§ Sphere sweeps). `compare` buckets by query kind × what vanilla hit (terrain / other / none).

`bake` reads `Bundles/shared/*.bundle` (not preloads) and `Bundles/maps/maps.bundle` in place
through rsf-assets' mmap reader (every block is stored; no unpack cache). It walks each
placed prefab's hierarchy for enabled Box/Sphere/Capsule/MeshColliders (triggers to the `.trig`
sidecar, § Semantics) and their
GameObject layer, storing each collider's local TRS chain. Ids → paths come from the truth dump's
`stringpool.json`. Bake is build-pinned like the proto codecs: re-bake per game build (and map:
26139947's 1000/12345 world differs from 25675327's; 26139947 bake: 1929 prefab ids, 1435 with
colliders, 3316 meshes, 96 s).
`--entity-prefixes a/,b/` also bakes every pooled `.prefab` path under those prefixes — runtime
entities the server spawns (autospawn, radtown, player, orebonus, burlap sack), used as dynamic
colliders; rsf-server's bake passes them (docs/server/GATHER.md). `--entities <truth entities.json>`
adds every networked entity prefab (misc deployables such as the confetti cannon, vehicles, crates,
animals; `--skip-prefixes` leaves some out); 26139947 with both: 4985 ids, 3056 with colliders, 67 MB.
The prefix list includes `assets/prefabs/missions/` (the portal dungeon's cells, NPCS.md § Mine
dungeon and group spawns). Before installing a rebake, `rsf-physics libdiff --library <installed>
--other <new> --stringpool <pool> [--allow-prefix <p>]` shows it is additive (meshes by content).
Every part also records its `PhysicMaterial` (`MATL` section, `ColliderLibrary::part_material`),
which only a rigid-body simulation reads.

### Installing a bake

Install by rename only: write the new file beside its target, then `mv` it over
(`cp stage/colliders5.bv4 out/physics/<build>/colliders5.bv4.new && mv out/physics/<build>/colliders5.bv4.new out/physics/<build>/colliders5.bv4`,
or `mv` straight from a stage on the same filesystem). Never `cp` onto an installed file: running
replays map `colliders5.bv4` (`mesh::bv4_map`) and parse each tree on its first sweep, and an
in-place write changes those pages under them. A mapped sidecar whose inode, size or mtime changed
panics on its next parse instead of reading changed bytes. `bv4-bake` (`task physics:bv4`,
`tools/bake-all.sh`) writes a temp file and renames it.

### Scene dump (world-generation meshes)

Road meshes (`GenerateRoadMeshes`: one `Road Mesh` GameObject per segment of a road with
hierarchy < 2, layer 16 World, road PhysicMaterial; rails and rivers likewise) are built by
`PathList.CreateMesh` from the `.map` paths and the generated terrain, so no bundle holds them;
porting the spline + terrain snap bit for bit is not worth it. Vanilla dumps them instead:
`task physics:scene` boots vanilla once per world with the truth mod's `SceneDump.cs`
(`ORACLE=scene tools/physics-oracle.sh - <out>`; run it on a clone, `SERVER_DIR=… PORT=…`,
backgrounded, a few minutes per world) → `out/physics/<build>/scene.<size>.<seed>.txt`: one line per
collider of the running world, vertices only for runtime meshes. `bake --scene <map>=<dump>`
(repeatable; a bare `<dump>` = the bake's `--map`) keeps the runtime meshes no entity owns as the
`WRLD` section, keyed by `library::map_key` (size + paths + terrain heights; a re-saved `.map`
keeps its key). `PhysicsWorld::from_map` places that map's parts as statics (owner 0), so
AntiHack ground/NoClip, LOS and placement see roads; a map without a dump gets none (the server
logs `N world-generation` colliders). Re-dump per build and per world (both are build-pinned).
`task physics:bake` dumps' worlds: 1000/12345 (`out/m2-<build>/`) and 2000/2026 bigmap
(`out/m2-<build>-2000/`, the botfarm/regress world).

Format 05 (`DSTR`) is `colliders5.bin`; readers reject newer formats, so 04's `colliders4.bin`
and 03's `colliders.bin` stay for branches that predate them. The `.bv4` sidecar is per file
(`task physics:bv4`; 05's equals 04's). Sidecars beside it (`.trig`, `.root`, `.door`, `.dorl`, `.bone`, `.targ`, `.dswp`, `.crn`) carry
data older readers ignore, so they add to a format without bumping it (§ Semantics).
`.biom` (`library/biome_visuals.rs`) holds each `BiomeVisuals`' inactive variants: a placement
keeps the variant for `TerrainMeta.BiomeMap.GetBiomeMaxType` at the component (or `OverrideBiome`)
from the map's own biome layer (`rsf_map::biome_max_type`). Its meshes join the library's after
`colliders5.bin`'s, so the `.bv4` cooked with a `.biom` covers them. No `.biom`: every placement
keeps the asset's variant.

### Load-time destroys (`library/destroy.rs`)

Prefab components that remove their GameObject's subtree in `Start`: `RandomDestroy`
(`SeedRandom.Value(position.Seed(World.Seed + Seed)) ≤ Probability`) and
`DestroyIfInMonumentNoBuildZone` (`IsBuildBlockedByMonument`: r 0.1 overlap with a
Prevent_Building collider whose tag names a monument). The walk resolves `m_Script` for them and
bakes, per prefab, each one's chain and the solid / ignore / prevent part indices under it
(`DSTR`); `World.Seed` per `map_key` comes from the map file names given to the bake.
`rsf_physics::map_placements` evaluates them; `from_map`, `scene-diff`, the rsf-physx oracles and
the PhysX item cells all place map statics through it. `World.Spawn` spawns in 0.2 s wall-clock
slices and `Start` runs after each, so a monument volume counts only for placements after it (m2:
the lighthouse, placement 781, leaves pole 38's wires up as in vanilla). Not resolved:
`autoFindMonument` tags (oil rigs, UW labs: no name baked). `scene-diff` 26139947: m2 ours-only
101 → 23, bigmap 468 → 86, missing unchanged (45 / 104); what is left is other mechanisms (vine
swinging trees, oil rig and harbor parts).

## Semantics worth knowing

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
  set per call site where vanilla's would hit them; today `SpawnDistribution.Sample` only (the
  site audit: fix-npc27, git history of research/npc-handover-1.md).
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
  unpaired, 0 keys with a duplicate-name level. Paired per prefab (unpaired 0 everywhere):
  floor.triangle.ladder.hatch 27, small_ramp.deployed 29, industrial.garage.door.deployable 24,
  gasstationwidegaragedoor 20, wall.frame.garagedoor 19, floor.ladder.hatch 15,
  floor.triangle.ladder.hatch.toptier 15, floor.ladder.hatch.toptier 14, door.hinged.elevator_door 14,
  siegetower.drawbridge_02 11, door.hinged.mboat.wood 11, siegetower.drawbridge_01/_03 10,
  shutter.wood.a 8, door.hinged.nms_hatch 7, door.hinged.toptier / door.double.hinged.toptier /
  door.hinged.security.{blue,black,green,red} / door.hinged.elevator_door_office /
  door.hinged.elevator_door_dilapidated 5, gates.external.high.{wood,stone,adobe,legacy} /
  door.hinged.bunker_hatch / wall.frame.fence.gate 4, door.double.hinged.{wood,metal,bardoors} /
  medieval.door.double.hinged.metal / door_test_static / wall.frame.cell.gate 3,
  door.hinged.elevator_inside_door_{office,dilapidated} / door.hinged.zigg_security_gate /
  door.double.hinged.industrial_a_b / door.hinged.shipping_container / wall.frame.shopfront 2, the
  other 39 prefabs 1. While Busy the leaves sweep (§ Door sweeps; without `.dswp` they sit at the
  target pose). Install: `doorposes.json` → `out/truth/<build>/`, then rebake (`.bin`,
  `.bv4`, `.trig`, `.root` stay byte-identical; only `.door` / `.dorl` change).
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
  (`walk::Sources::locate_mesh`). Before fix-io41 they were skipped as null meshes, e.g. the
  reactive target's board (convex Cylinder). 26139947: 24 prefabs gain parts (monuments, mine
  tunnel exits, oases, `reactivetarget_deployed`). `--no-builtin-meshes` bakes without them.
- **Unity starting-inside rule.** A ray starting inside a collider, or a sweep starting in overlap,
  does not hit it. The terrain overlaps only where a volume meets its surface (no thickness).
- **Narrowphase.** Mesh raycasts are the PhysX 4.1 BV4 port (bit-exact; ties on the lower
  triangle ordinal reproduce the brute force through the BVH). Mesh sphere sweeps are the
  PhysX-exact port too (§ Sphere sweeps), as are sphere sweeps against library capsules and boxes.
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
  calls matched). A gdb run of a box-and-car drop on vanilla (2026-12-03, 320 frames) measured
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

## Results (2026-10-18, build 25675327, map 1000/12345)

- Unit tests: 44 (per shape, BVH, terrain, codec, world, dynamics, threads). `cargo test -p rsf-physics`.
- Golden: `tests/golden_raycast.rs` replays rust-seed-reversal's `traces/25675327-raycast-oracle`
  (vanilla `Collider.Raycast` answers): 112,275 casts, 23,794 hits, **0** hit/miss, distance,
  point or triangle differences. Skips with a message if the trace is absent (`RSF_RAYCAST_TRACE`).
- Bake: 80 prefab ids → 74 with colliders; 2,312 box, 12 sphere, 480 capsule, 5,342 mesh parts;
  730 meshes / 619,832 triangles; 35 s with a warm unpack cache.
- Load (`rsf-physics bench`, release, 16 threads): library load 73 ms, world build 4 ms, 9,880 static
  colliders, ~44 MB estimated; raycast (50 m) 0.66 M/s single, 5.5 M/s rayon; spherecast r 0.2
  0.18 M/s / 1.5 M/s; `check_sphere` 1.4 M/s single.
- Vanilla oracle (20,000 player-like probes, four masks, ¼ sphere sweeps): hit/miss **98.44 %**
  agree; of shared hits 97.44 % within 1 cm, 3.2 % bit-exact distance, 97.66 % same layer;
  terrain `GetHeight` and `GetNormal` **100 % bit-exact**.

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

### Sphere sweeps (siege `MoveMountAnchor`, mortar `DoMovement`)

**Meshes (non-convex): ported, bit-exact** (2026-11-12). `mesh::sweep_sphere_scene` is the scene
layer (`GeomQueryAny::geomHit` clip, as for terrain below) around `mesh::sweep_sphere_physx`, which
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
- Static poses go through the game's pairwise quaternion normalisation
  (`math::physx::quat_normalized`). The source-built PhysX sums sequentially, so for about half
  the meshes it stores other bits; `mesh-sweep-check` skips those (it says how many).

Oracle: `rsf-physx`'s `mesh-sweep-check [--parts P --n N]` (`UNIT=1` for unit-scale meshes)
sweeps random spheres at World-layer meshes of the 26139947 map through PhysX 4.1.2 and ours:
21,600 scaled + 13,600 unit queries, 0 differences in hit/miss, distance, point or normal (face
indices are post-cook, not compared).
`tests/golden_sweep.rs` pins one case per contact kind plus a vanilla anchor cast (s12).

**Convex cooking: oracle, bit-exact** (2026-12-02). Vanilla's cooked hulls are truth `convexhulls.json`
(TRUTH-EXTRACTOR.md); `rsf-physx convex-cook --hulls <it> [--search]` cooks each source mesh through PhysX
4.1.2 with PhysX's default convex setup (no PxConvexFlags beyond eCOMPUTE_CONVEX; UnityPlayer.so links the
same 4.1.2 source as "PhysX-Custom") and compares every hull word (AABB, COM, edges, internal, vertices,
polygons, vertexData8, getMassInformation): Module_FuelTank_COL equal; `--search` rules out eQUANTIZE_INPUT,
eFAST_INERTIA_COMPUTATION and eSHIFT_VERTICES. It then runs `rigid::body` setMassAndUpdateInertia over three
vanilla cars' shapes with the cooked hull in place: inverse mass/inertia, mass frame and the Rigidbody reads
equal. Before 2026-12-02 tools/tap `PxShapes.Record` wrote the hull's first HullPolygonData words as its
vertices (data/vectors/server/hurt-crude); its getMassInformation words were right.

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
Earlier fits against `Collider.bounds` or the transform (2026-11-08/12, no live shape) are moot:
the misses were the turn sign, the normalisation order and `TransformPoint`.

### Native oracle (`tools/unity-native/physx_oracle.c`)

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
  (height bounds include 0, as Unity's field: § terrain vs vanilla below),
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
- **`new Ray` twice.** `compare` now normalises like `PhysicsOracle` (ray, then the query).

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
normal (before: ~93 % of hits off in distance bits). The heli strafe check's
`RefreshTargetPosition` ground point now matches vanilla's bits (x 130.0000153, from
`(x / rowScale) · rowScale`).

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

### Pruner order (`world/pruner/`, 2026-11-13)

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

### Static tree bounds (`math/px_bounds.rs`, 2026-11-26)

An entity collider's leaf in the static tree is `Gu::computeBounds(geom, pose, 0, NULL, 1.01)`
(UnityPlayer.so 26139947 0x201ec50; `SQ_PRUNER_INFLATION`, rodata 0x160548), on create and after a
transform sync alike. `Collider::px` carries the shape it bounds (`library::place::px_shape`): the
static-actor pose (`TransformPoint(center)`, `quat_normalized_seq`; § Sphere sweeps, capsules), a box's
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
    Our tick baseline now outlives the session too (`persist::sleeper::on_disconnected`); an
    earlier seeding gave 47/122. View angles stay raw and off the player's rotation
    (`entity/tick.rs`), so it no longer costs regress `too_far` rejections (2026-11-04:
    combat2-eats-s18 105, siege-wire-s4 164 differ, unchanged).
- Loaded bodies (start-save, ~12k of the cluster's fields): ours keeps them asleep where the save
  put them. Vanilla's pile at the bot spawns wakes up on each new drop, so they creep mm–cm (p50
  0.3–0.5 cm, p90 17–25 cm). The `PhysImpact` `signalfromserverex` signals the replays miss come
  from those same jostles. **Not reachable**: a save holds no velocities, sleep counters or
  contact caches, and rsf-physics has no PhysX solver.
- Not bit-exact even when fresh, for three reasons. Ours never rotates (no angular velocity,
  so rot is off by up to 180°). Ours has no body–body contacts. And the noise draws are
  unrecorded: `Vector3Ex.Range` noise in `GetDropVelocity` needs the RandTap sites added
  2026-11-04, which stay unverified until a new capture.
- Recommendation: botfarm piles every death at two spawn points. Spreading the bots out, or
  clearing corpses between windows, would take most of the loaded drift out of the diffs.

## Open questions

- Missing geometry: road meshes come from the scene dump (§ Scene dump). `junkpile_base` belongs
  to the junkpile entities (library, dynamic). Runtime-enabled monument meshes (underwater-lab
  hatch tubes, oil-rig tubes, harbor barbed wire) are still absent;
  the spike's `scene-diff` lists them (research/physx-spike.md on branch spike-physx).
- Terrain hits differ by >1 cm on 24 probes: PhysX heightfield cell diagonal and i16 quantisation
  are modelled (diagonal (x,z)–(x+1,z+1)), not transcribed.
- Mesh rays 87.92 % bit-exact on Linux (§ Linux oracle). The rest are probably the shape-local
  pose PhysX holds for child colliders. Sweeps: § Sphere sweeps.
- `WaterSystem.Trace` (water bit in `GamePhysics::trace_all_unordered`, `water.rs`): the calm-sea
  plane at `OceanLevel` 0 on Ocean | Oceanside topology only; waves (`OceanSimulation` spectra) are
  not simulated — matched vanilla's mortar-shell sea impacts (hunt-11 s4).
- Not modelled: water ignore volumes, terrain ignore volumes
  (`TerrainCollisionTrigger`, a `GamePhysics::terrain_ignore` hook exists), deep sea,
  `ValidBounds.worldBounds` (pass `outer_bounds`), entities nested in monument prefabs (may
  double up with W1's `.sav` entities).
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
