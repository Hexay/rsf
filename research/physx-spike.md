# PhysX spike: vanilla-exact rigid bodies (2026-11-10, build 26139947)

Question: can real PhysX replace the replay pins for rigid bodies (dropped items, corpses, bags,
vehicles)? Short answer: **yes for single bodies against statics**. PhysX 4.1.2, built from
source, reproduces vanilla's per-step poses **bit for bit** in 13 of 15 box-ground cases. It does
the same on 5 of 9 real-world drops: terrain heightfield and map mesh colliders built from the
`.map` and colliders.bin. Every remaining case has a named cause (§ Results).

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
| Mesh statics | cookingOptions **30** (faster sim, cleaning, weld, fast midphase → BV4, weld tolerance 0), vertices = colliders.bin bit for bit, material 0.3/0.3 on both meshes tried | DropWorld `scol` dump |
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
4. Terrain and meshes are §-Facts as listed. A static `MeshCollider` is one PxRigidStatic at the
   collider transform with `PxMeshScale(lossyScale)`. rsf-physics' `Geom::Mesh` pose and scale
   already match it (swing_bridge's lossy 1+1 ulp included).

## Tools

- Oracle: `tools/truth/src/DropOracle.cs` + `DropWorld.cs`; `ORACLE=drop SERVER_DIR=<clone> PORT=29240
  tools/locked.sh vanilla tools/physics-oracle.sh <cases> <answers>`. Grounds: `flat`, `tilt<deg>`
  (static 40×1×40 box at y 600), `world@x,z` (the real world under a down ray; dumps the hit
  collider, terrain patch heights/holes, mesh vertices and every collider within 4 m). Bodies:
  `item:`, `entity:`, `raw-box:hx,hy,hz[:CollisionDetectionMode]`.
- Cases: `crates/rsf-physx/data/drop-cases.txt` (box ground), `drop-world-cases.txt` (spots from
  `drop-spots`, which lists bare-terrain and lone-mesh spots on the map).
- Replay: `crates/rsf-physx/target/release/drop-spike <answers> [--case X] [--trace] [--masses]
  [--sweep-ground N]` (run from the checkout root for world cases; `--map`/`--library` override
  build 26139947's). `replay::Setup::default()` is the vanilla mapping; the variant table keeps
  the alternatives that were ruled out.
- Answers (gitignored): `out/physx/drop-answers2.txt`, `out/physx/drop-world-answers.txt`.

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
| terr-slope17-box | terrain | **none** | 0 | |
| mesh-a-box / mesh-a-stones (train_crane_a, 2090 v) | mesh | **none** | 0 | |
| mesh-b-box / mesh-b-tumble (swing_bridge, 5300 v) | mesh | **none** | 0 | |
| terr-flat-box / -wood | road | 10 / 18 | 8 cm / 9e-5 m | surface is the runtime `Road_Mesh`: not in colliders.bin |
| terr-slope24-tumble | terrain | 15 | 0.58 m | gravestone capsule and autospawn saplings near (not in the map bake) |
| terr-slope24-ak | terrain | 2 | 0.28 m | AK com: rotated body far from the origin lands on a 2⁻¹⁸ grid, not reproduced |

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
- **Missing static geometry** (blocks terrain/world exactness more than PhysX does): runtime
  `Road_Mesh`, autospawn resources (trees, saplings, cacti: entities, not placements), some
  monument props (gravestone), static capsules (`statics::placements` skips them), and
  **PhysicMaterials**, which colliders.bin lacks. The replay takes them from vanilla's dump; the
  server needs them baked.
- **Multi-body piles**: PGS depends on actor/shape/pair order. Untested.
- **Loaded saves**: a `.sav` has no velocities, wake counters or contact caches.
- **Callbacks**: OnCollisionEnter order drives merges and PhysicsEffects; pins stay until contacts match.
- **Build**: ~4 min cold C++ build; `rsf-physx` stays a standalone workspace (path deps on
  rsf-map and rsf-physics only), so master's build and the gate never compile it.

## Integration estimate (revised)

1. Mass properties: done for uniform-scale bodies. Rotated/scaled child poses need 1–2 days.
2. Static scene: terrain and mesh mapping proven. What remains is bake work: PhysicMaterials,
   static capsules, the road meshes, and autospawn entity colliders added as statics when spawned.
   3–5 days.
3. Server integration (world resource, 16 Hz step on `Time.fixedTime`, DroppedItem/corpse/bag
   bodies replacing `item_physics`, kinematic entity colliders, contact callbacks, pins as
   fallback): 1–2 weeks.
4. Piles and insertion order: measure on botfarm windows. Open-ended.
5. Vehicles: separate project, 4–6 weeks or more.

## Recommendation

**Go.** Every single-body mapping question that decides exactness is answered: mass frame, CCD
modes, terrain heightfield and mesh cooking. Do step 2's bake work next, then step 3.
