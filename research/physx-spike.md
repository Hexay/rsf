# PhysX spike: vanilla-exact rigid bodies (2026-11-10, build 26139947)

Question: can real PhysX replace the replay pins for rigid bodies (dropped items, corpses, bags,
vehicles)? Short answer: **yes for single bodies against statics**. PhysX 4.1.2, built from
source, reproduces vanilla's per-step poses **bit for bit** in 13 of 15 box-ground cases. On
real-world drops the whole static scene now comes from our own data: terrain, map placements,
the world-generation road meshes, PhysicMaterials and autospawn entities from colliders.bin.
That gives 12 of 14 bit-exact on one vanilla boot and 10 of 14 on another. Every remaining case
has a named cause (§ Results).

## Facts (with sources)

| Fact | Value | Source |
|---|---|---|
| Unity | 6000.3.15x1-13 (a91cf34396ee) | `UnityPlayer.so` strings, `globalgamemanagers` header |
| PhysX | **4.1.2**, Unity's fork "PhysX-Custom", statically linked | `mov edi, 0x04010200` (PX_PHYSICS_VERSION) ×6 in `UnityPlayer.so`; `/home/runner/work/PhysX-Custom/...` source paths |
| Compiler | clang 15.0.6 (Unity LLVM), LLD 15 | `.comment` of `UnityPlayer.so` |
| Fixed step | **0.0625 s** (16 Hz), maximumDeltaTime 0.125 | Bootstrap.cs:90-91; asset TimeManager says 0.03125 |
| Solver iterations | **3** pos / 1 vel (asset 6/1) | Bootstrap.cs:360 sets 3; runtime dump |
| Global settings | gravity −9.81, bounce threshold 2, sleep threshold 0.01, default contact offset 0.01, max depenetration 10, max angular speed 7, improvedPatchFriction off | DropOracle runtime dump (`Physics.*`) |
| Scene | MBP broadphase, PGS, patch friction, **PCM**, scene CCD on, wake-counter reset 0.4 s, enhanced determinism off | DynamicsManager bytes; spike variants (SAT diverges at first contact everywhere) |
| CCD threshold | `PxSceneDesc::ccdThreshold` **≤ 0.1** (any of 1e-4…0.1 matches; PhysX's default FLT_MAX does not) | backpack, rawbox-cd-tilt variants |
| Default material | "Generic", friction 0.6/0.6, bounciness 0, Average | `globalgamemanagers.assets` |
| Terrain | TerrainCollider = PxHeightField of the `.map` "terrain" shorts, res 1025, heightScale 1000/32766, rows along x, **tess bit set** (diagonal (x,z)–(x+1,z+1)), material 0.6/0.6, no holes | DropWorld dump; terr-slope17 exact with tess, divergent without |
| Mesh statics | cookingOptions **30** (faster sim, cleaning, weld, fast midphase → BV4, weld tolerance 0) on every one of the 8,289 static and 67 dumped entity MeshColliders; vertices and triangles = colliders.bin bit for bit | DropWorld `scol`/`ncol`, SceneDump |
| Road meshes | `GenerateRoadMeshes` (RunOnCache): per road with hierarchy < 2, `PathList.CreateMesh` → one `Road Mesh` GameObject per segment, layer 16, its position only, MeshCollider with the road PhysicMaterial (0.4/0.4); 1000/12345 has 7 (Road 0). Rails (`GenerateRailMeshes`) and rivers (layer 4) work the same way; the map has none | GenerateRoadMeshes.cs, SceneDump |
| Static scene | 9,118 enabled solid map-owned colliders in vanilla; ours pairs 9,073 at a bit-equal GameObject position, rotation 9,072, lossyScale 9,073, PhysicMaterial 9,073 | `scene-diff` |
| autoSyncTransforms | off while running: ServerMgr calls `Physics.SyncTransforms()` once per update | ServerMgr.cs:988-998 |

What the server sets per body:
- **DroppedItem**: `AddComponent<Rigidbody>` at spawn (DroppedItem.cs:605), drag 0.1 / angular drag 0.1,
  ContinuousSpeculative, sleepThreshold max(0.05, global). Collider = the world model's, on a **child**
  GameObject. `Item.Drop` sets only the linear velocity.
- **Corpse**: BaseCorpse.SetupRigidBody adds a box 2× the ragdoll's primary collider, mass 10,
  damping 0.5/0.5, ContinuousSpeculative.
- **Bag** (item_drop_backpack): the prefab's Rigidbody, **ContinuousDynamic**, damping 1/3, com (0, 0.125, 0).
- **Vehicles**: CarPhysics forces on PhysX WheelColliders; out of scope here.

## Mapping Unity → PhysX (what made the cases exact)

1. **Collider local pose goes through world space.** Unity derives a child collider's shape pose
   as `f32(f32(bodyPos + offset) − bodyPos)` per axis. It does so before the drop rotation
   applies, so the rounding is axis-aligned. Vanilla's `centerOfMass` read-back shows it: item-wood
   com.y = −2⁻¹² against a box centre of −2.527e-4. Replaying with the exact centre diverged at the
   first contact. With the rounded centre, item-wood, item-stones, item-bandage and the corpse
   became bit-exact.
2. **Mass frame = `PxRigidBodyExt::setMassAndUpdateInertia(mass)`** over those shapes. Its step
   order (scale density, centre, diagonalise) reproduces Unity's inertia bit for bit for every
   uniformly scaled body. `drop-spike --masses` compares five orderings. Read-backs of mass and
   inertia are lossy, because PhysX stores inverses (3.5 reads back as 3.4999998). Compare against
   Unity's cached values, not `getMass()`.
3. **ContinuousDynamic = `eENABLE_CCD`**, confirmed by rawbox-cd-flat. It also needs a scene
   `ccdThreshold` ≤ 0.1. At the default FLT_MAX, PhysX's fast-moving cull drops the sweep: the
   backpack penetrated where vanilla stops at exact contact (v = 0 at step 10). ContinuousSpeculative
   = `eENABLE_SPECULATIVE_CCD`. Discrete = no flag.
4. Terrain and meshes are §-Facts as listed. Every static collider is one PxRigidStatic at its
   GameObject's world transform (`ColliderLibrary::placed_parts`: position, rotation and engine
   `lossyScale`). The shape's local pose is `center × lossyScale`, plus the axis turn for a
   capsule. The geometry is scaled by `|lossyScale|`; a mesh gets `PxMeshScale(lossyScale)`
   (`statics::actor`). Entities nested in monuments are map placement parts too: an entity
   collider with the same pose is added once.
5. Actor creation order did not matter in any world case (reversed, terrain last: same bits).

## Tools

- Oracle: `tools/truth/src/DropOracle.cs` + `DropWorld.cs`; `ORACLE=drop SERVER_DIR=<clone> PORT=29240
  tools/locked.sh vanilla tools/physics-oracle.sh <cases> <answers>`. Grounds: `flat`, `tilt<deg>`
  (static 40×1×40 box at y 600), `world@x,z` (the real world under a down ray; dumps the hit
  collider and the terrain patch heights/holes; after the steps, every collider within 4 m of the
  body's path as `near` + `ncol <owning entity and its pose>` with full fields and mesh data),
  `auto@x,z[,filter]` (above the nearest entity collider whose prefab contains the filter:
  autospawns differ per boot). Bodies: `item:`, `entity:`, `raw-box:hx,hy,hz[:CollisionDetectionMode]`.
  `SCENE=<file>` also dumps every collider of the world first (`SceneDump.cs`; ~13k lines,
  vertices only for runtime meshes).
- Bake: `rsf-physics bake … --scene out/physx/scene.txt --out out/physx/colliders-26139947.bin`
  (`task physics:bake`'s flags plus `--scene --build 26139947`) adds the `WRLD` (road meshes)
  and `MATL` sections. **Not written over `out/physics/26139947/colliders.bin`:** readers on other
  branches reject unknown sections.
- `scene-diff <scene.txt>`: vanilla's statics against ours (position/rotation/scale/material,
  missing and ours-only lists).
- Cases: `crates/rsf-physx/data/drop-cases.txt` (box ground), `drop-world-cases.txt` (spots from
  `drop-spots`: bare terrain, lone-mesh tops, road mid nodes, monument mesh tops).
- Replay: `crates/rsf-physx/target/release/drop-spike <answers> [--case X] [--trace] [--masses]
  [--sweep-ground N]` (run from the checkout root for world cases; `--map`/`--library`/
  `--stringpool` override `statics::{MAP, LIBRARY, STRINGPOOL}`). World cases print each dumped
  entity collider against the library (pose, lossyScale, material, vertices, triangles).
  `replay::Setup::default()` is the vanilla mapping; the variant table keeps the alternatives
  that were ruled out. PhysX's cooking warnings go to stdout: grep the result lines.
- Answers (gitignored): `out/physx/drop-answers2.txt`, `drop-world-answers3.txt` (boot A, `near`
  around the start only), `drop-world-answers4.txt` (boot B, path-wide `near`), `scene.txt`.

## Results (default setup)

| case | ground | first differing step | end error | cause if not exact |
|---|---|---|---|---|
| rawbox-flat / -tumble / -tilt15 / -disc-flat | box | **none** | 0 | |
| rawbox-cd-flat / rawbox-cd-tilt | box | **none** | 0 | (was step 8, 18 cm: ccdThreshold) |
| item-rock / -wood / -stones / -bandage | box | **none** | 0 | (wood/stones/bandage were step 9–10: world rounding) |
| corpse | box | **none** | 0 | (was step 9) |
| backpack (15°) / backpack-flat | box | **none** | 0 | (was step 9, 2 cm: ccdThreshold) |
| rawbox-tilt (25°) | box | 9 (50 ulp, v.z) | 8.7e-8 m | friction direction at first full contact; not ground q (±2 ulp sweep), not scene flags, not CCD |
| item-ak | box | 9 | 3.4e-7 m | inertia 1–2 ulp: non-uniform lossy scale 1.1±1 ulp; no PhysX ordering matches, read-back inertia is exact |
World cases, all statics from our data (no dumped geometry or materials), boot A → boot B:

| case | ground | first differing step A / B | cause if not exact |
|---|---|---|---|
| terr-flat-box | road mesh | **none** / 10 (was 10, 8 cm) | B: a hot air balloon (a dynamic vehicle) parked on the road; no rigid bodies but the drop are replayed |
| terr-flat-wood | road mesh | **none** / **none** (was 18) | |
| terr-slope17-box | terrain | **none** / **none** | |
| terr-slope24-tumble | terrain, junkpiles, trees | **none** / 15 (was 15, 0.58 m) | A: needed the junkpile entities and Halloween collectable capsules. B: contact with douglas_fir_b (uniform lossy 0.515 mesh): pose, scale, vertices, triangles and material all bit-equal; baking the scale into the vertices gives the same bits |
| terr-slope24-ak | terrain | 10 / 7, ≤ 1e-3 m | AK com (§ Blockers), was step 2 / 0.28 m |
| mesh-a-box / -stones, mesh-b-box / -tumble | map meshes | **none** / **none** | |
| road2-tumble (new) | road mesh | **none** / **none** | |
| harbor-box (new) | monument mesh | **none** / **none** | |
| lighthouse-stones (new) | monument mesh (10,726 v) | **none** / **none** | |
| auto-res-box (new) | tree, then a capsule | 42 (A dumped no colliders at the landing) / 39, 161 ulp, 5e-4 m | B: the Halloween stone collectable's capsule (lossy 1+1 ulp, rotated root); three half-height spellings tried, none exact |
| auto-ore-tumble (new) | metal ore node | **none** / **none** | |

Terrain: in the two dumped 17×17 patches, 552 of 578 read-back heights equal `short/32766` bit for
bit. The other 26 differ only in the last bit and still round to the same `.map` short. The PxHeightField takes the
shorts themselves, and terr-slope17's exact replay confirms it.

## Blockers and risks

- **Rotated/scaled child colliders**: two ulp-level gaps in Unity's transform composition, the
  AK com far from the origin and inertia under non-uniform lossy scale. Next probe: dump
  `rb.worldCenterOfMass` and the collider's `localToWorldMatrix` for rotated drops at several
  positions, or read Unity's shape-pose code in `UnityPlayer.so` (`tools/il2cpp` Ghidra setup).
- **25° friction ulps**: 50 ulp at the first full contact, end error 1e-7 m. Candidates: Unity
  fork patches in patch friction, or `frictionOffsetThreshold`/`solverOffsetSlop`. Cheap to leave.
- **Static geometry: nearly closed.** Road meshes and materials are now baked, and capsules
  are mapped. Autospawn entities come from the library at the pose vanilla dumped (on the server:
  the entity's own transform). `scene-diff` still lists these gaps:
  - 45 vanilla colliders we lack: 8 `TerrainMargin` planes (off the map) and 37 runtime-enabled
    monument meshes (underwater-lab `volume_module` hatch tubes, oil-rig `env_volume_tube`,
    harbor barbed wire). 21 of the 37 have a null mesh.
  - 101 of ours that vanilla lacks: 32 meshes and 30 layer-14 capsules of
    `powerline_pole_a_climbable`, 18 harbor meshes, a few oil-rig boxes. These are probably
    `Server Cull` / `RealmedRemove`.
  - Vehicles and other rigid bodies near a drop are not replayed.
- **Two contact gaps on bit-equal inputs** (boot B): a uniformly scaled tree mesh
  (slope24-tumble) and a capsule on a rotated root with lossy 1+1 ulp (auto-res-box). The next
  probe is a box-ground oracle case per shape (`DropOracle` ground `mesh:<prefab>` /
  `capsule:`), so that one contact can be compared in isolation.
- **Server impact of the road meshes** (`PhysicsWorld::from_map` adds `WRLD` parts as layer-16
  statics): § Server.
- **Multi-body piles**: PGS depends on actor/shape/pair order. Untested.
- **Loaded saves**: a `.sav` has no velocities, wake counters or contact caches.
- **Callbacks**: OnCollisionEnter order drives merges and PhysicsEffects; pins stay until contacts match.
- **Build**: ~4 min cold C++ build; `rsf-physx` stays a standalone workspace (path deps on
  rsf-map and rsf-physics only), so master's build and the gate never compile it.

## Server

`tools/fixgate.sh` on 9a44bbd passed with the stock library: build, test, clippy, and regress
130/130. `RSF_REGRESS_COLLIDERS=out/physx/colliders-26139947.bin regress run` (road meshes and
materials loaded by the server) also passed 130/130. Every entry's summary is identical to the
stock run, so no pinned window touches a road. Down rays onto the road now hit our `Road_Mesh`
at vanilla's point bit for bit (terr-flat, `check::world`); before they hit the terrain below.
To use the road meshes in the server, master's readers must know `WRLD`/`MATL`. Then re-bake
`out/physics/26139947/colliders.bin` with `--scene`.

## Integration estimate (revised)

1. Mass properties: done for uniform-scale bodies. Rotated/scaled child poses need 1–2 days.
2. Static scene: done for the map (road meshes, materials, capsules, autospawn entities via the
   library). Left: the 45/101 `scene-diff` gaps, the two contact gaps on bit-equal inputs, and
   rails/rivers on a map that has them (same `--scene` path, untested). 1–2 days.
3. Server integration (world resource, 16 Hz step on `Time.fixedTime`, DroppedItem/corpse/bag
   bodies replacing `item_physics`, kinematic entity colliders, contact callbacks, pins as
   fallback): 1–2 weeks.
4. Piles and insertion order: measure on botfarm windows. Open-ended.
5. Vehicles: separate project, 4–6 weeks or more.

## Recommendation

**Go.** Every single-body mapping question that decides exactness is answered: mass frame, CCD
modes, terrain heightfield and mesh cooking. Do step 2's bake work next, then step 3.
