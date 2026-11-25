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

1. **Collider local pose goes through world space** (stage 9: `local_pose::unity`). Unity maps the
   collider's world centre `TRS(p, q)·c` back through the body's worldToLocal matrix (rotation
   q⁻¹, translation `R⁻¹·(−p)`), so the result lands on a grid set by |R⁻¹·p|. Unrotated, that is
   `f32(f32(bodyPos + offset) − bodyPos)` per axis. Vanilla's `centerOfMass` read-back shows it: item-wood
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
4. Terrain and meshes are §-Facts as listed. Every static collider is one PxRigidStatic. A mesh
   actor sits at its GameObject's world transform (`ColliderLibrary::placed_parts`: position,
   rotation, engine `lossyScale`) with `PxMeshScale(lossyScale)`. A box, sphere or capsule actor
   sits at its world centre, `position + Matrix4x4.Rotate(rotation)·(center × lossyScale)`,
   rotated `rotation × turn`. A capsule's Y turn is −90° about z: (0, 0, −½√2, ½√2). The
   shape's local pose is the identity (`statics::actor`). Entities nested in monuments are map
   placement parts too: an entity collider with the same pose is added once.
6. **Ignored layer pairs are suppressed** (stage 5, from Unity's shader: § Sleep rule). The
   scene filter takes Unity's collision matrix (`SceneCfg::collides`, `Shape::layer`). This
   matters because PhysX 4.1's sleep test uses `clusterFactor = 1 + counted pairs` for both
   the energy threshold and the wake-counter reset (DyBodyCoreIntegrator.h `updateWakeCounter`).
   One pair more or fewer moves the sleep step.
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
- Bake: on master since fix-physbake: `task physics:scene physics:bake` writes
  `out/physics/26139947/colliders4.bin` (format 04: `WRLD` road meshes per map, `MATL`); the
  spike reads it (`statics::LIBRARY`). docs/physics/PHYSICS.md § Scene dump.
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

### Stage 4 (boot C, `out/physx/stage4-answers.txt`)

Isolated prefab cases are on a box ground (`DropOracle` ground `prefab:<path>,<q>,<scale>`,
`data/drop-prefab-cases.txt`):
- **Tree mesh.** douglas_fir at 0.515 (side, tumble, s1, q0): all **bit-exact**. Scaled-mesh
  contact is exact. fir-top starts in penetration (38 ulp at step 1).
- **Collectable capsule.** stone-top/-side/-top-q0 went from step 5/1/5 to **bit-exact** with
  the centred-actor capsule mapping (§ Mapping 4). stone-tumble now differs only by its sleep
  step (31).
- **Kinematic rigid bodies:** none. No tree or stone has a Rigidbody (`nrb 0 0`).

World cases: tess (filter matrix) / no-pairs (ignored layers dropped):

| case | C tess | C no-pairs | note |
|---|---|---|---|
| auto-res-box | **none** | 41 | was 39/42: capsule mapping + L29 sphere pairs; B tess also **none** |
| terr-slope24-tumble | 25 (sleep) | 25 | +1 constant phantom pair from step 0 was exact; the L29 sphere enters later and doesn't fix it |
| road2-tumble | 24 (sleep) | **none** | an L28 PreventMovement placement AABB counted in ours |
| auto-ore-tumble | 22 | 22 | B: no-pairs exact, tess not (L28 pairs) |
| terr-flat-box | 10 | 10 | parked hot air balloon (dynamic, not replayed) |
| terr-slope24-ak | 13 | 13 | AK com ulps |
| flat-wood, slope17, mesh-a/b ×4, harbor, lighthouse | **none** | **none** | |

Every remaining world gap except AK and the balloon is a sleep-step difference: identical bits
until vanilla sleeps 1–7 steps earlier or later. Dropping layer 28 alone fixes road2 and
auto-ore but breaks flat-wood (3 boots) and auto-res B. So the counted-pair set is not "all
ignored layers" or "none". (Stage 4's flat-wood reading was wrong: wood's world model is
layer 31, which collides with 28, so its L28 pairs are real ones. § Sleep rule.)

### Sleep rule (stage 5)

- **PhysX 4.1.2.** `clusterFactor = 1 + numCountedInteractions`. The count goes up only for
  a `ShapeInteraction`: a non-trigger pair whose filter returns neither eKILL nor eSUPPRESS
  (ScShapeInteraction.cpp, ScScene.cpp `registerInteractions`). eSUPPRESS makes an
  `ElementInteractionMarker` and a trigger makes a `TriggerInteraction`. Neither is counted.
  Kinematic/static pairs are suppressed by PxPairFilteringMode, so they are not counted either.
- **Unity's filter shader** (stripped `UnityPlayer.so`, 0x15b68a0, found via its
  `eTRIGGER_DEFAULT` 0x414 / `eCONTACT_DEFAULT` 0x401 constants). filterData word0 is the layer
  bit and word1 is the collision mask. If `fd1.word1 & fd0.word0` and `fd1.word0 & fd0.word1`
  are both zero, the shader returns **eSUPPRESS**. If they disagree, Unity's include/exclude
  override bits decide. A pair listed by Physics.IgnoreCollision (a hash-set lookup) is also
  eSUPPRESS, and so are two flag groups in word2's high half. The layer test runs before the
  trigger test, so a trigger on an ignored layer is suppressed as well. Otherwise the pair gets
  `0x401` (plus `eDETECT_CCD_CONTACT` per its CCD mode), or `0x414` for a trigger, and returns
  eDEFAULT. **Rule: only layer-colliding, non-trigger broadphase pairs count toward sleep.**
  The shim now does exactly that (`SceneCfg::ignored = IGNORED_SUPPRESS`, the default).
- **Probe:** `drop-spike --pairs` prints each step's counted number and partners (PhysX
  internals via `cpp/pairs.cpp`, `World::pairs`). Vanilla's AABB pairs are estimated from the
  `near` bounds and the scene dump.
- **World cases, 3 boots × 14, bit-exact:** counted-ignored (stage 4) 26/42 → suppress
  **31/42**. road2 is exact on all 3 boots (it was step 24 on all 3). flat-box A and auto-ore A
  are now exact. Sleep-only gaps left: 2, both in boot C at the junkpile spot. auto-res-box
  sleeps at 41 where vanilla sleeps at 42. terr-slope24-tumble sleeps at 31 where vanilla
  sleeps at 25; stage 4's "+1 phantom pair from step 0" matched it. Vanilla's bounds show no
  colliding-layer collider that we lack, so vanilla has one more counted pair there than we
  can see. The other gaps are contacts: the balloon, AK com, auto-ore C step 22, and
  slope24-tumble B step 15.

### Stage 6: where piles split (itemphys-poses-s10, `physx_trace` vs `item_tracks`)

In time order, the first sample where each body leaves vanilla's path:
- **Launch, items 1–2 (5.3 s, 7.6 s).** Step 1 already differs: the vertical velocity is
  vanilla's, the heading is not (ours yaw 0, vanilla ≈ 177°). `PlayerInventory.GetDropVelocity`
  uses `eyes.BodyForward()`. `eyes.bodyRotation` is set from `transform.rotation` at `ServerInit`
  and changes only when a tick's view angles differ from `viewAngles`. The bot ticks aim (0,0,0)
  equal to the initial `viewAngles`, so vanilla keeps the rotation of the player's spawn in an
  earlier window. The save holds the transform, not the body (stage 7: ported, and recorded by
  BodyTap, docs/server/PHYSX.md § Recorded inputs). All later items land on a pile these two shape.
- **Corpses (4 in s10).** `SetupRigidBody` launches with `Vector3Ex.Range` draws that RandTap
  doesn't record. Ours starts at the mean. Fix: record the site.
- **Saved bags (11 in s10).** These are dynamic and asleep in vanilla. The save holds Euler
  angles, which are not their in-memory quaternion. Every ~10 s `Buoyancy` wakes them (§ docs
  PHYSX.md). Now dynamic here, with wakes pinned from their tracks: rests within 2 mm (median).
- **Spawned deployables (piano, electrical branch, CCTV).** An item resting on one splits by
  1e-7–3e-5 m at its first contact. `entity.spawn` now keeps Unity's exact `LookRotation`
  quaternion (`StoredRotation`): CCTV moved by ulps, the piano did not. Open: whether these
  prefabs carry a kinematic Rigidbody (a kinematic actor, not a static). Probe: a DropOracle
  `prefab:` ground.

### Stage 8: launches (repro physx8/r1–r2, BodyTap `launch`)
Item launches were already exact; the client saw drops 1–2 only at a late group snapshot, so
their spawn time, place and identity were wrong. Fixed by recording each spawn. Corpses lacked
`OnKilled`'s velocity push. Every launch now equals vanilla's bit for bit; numbers: docs PHYSX.md.
Stage 9 (centre of mass exact; piles split at each item's first terrain contact): docs/archive/physx/physx-stage9.md.

Terrain: in the two dumped 17×17 patches, 552 of 578 read-back heights equal `short/32766` bit for
bit. The other 26 differ only in the last bit and still round to the same `.map` short. The PxHeightField takes the
shorts themselves, and terr-slope17's exact replay confirms it.

## Blockers and risks

- **Rotated/scaled child colliders**: two ulp-level gaps in Unity's transform composition, the
  AK com far from the origin and inertia under non-uniform lossy scale. Next probe: dump
  `rb.worldCenterOfMass` and the collider's `localToWorldMatrix` for rotated drops at several
  positions, or read Unity's shape-pose code in `UnityPlayer.so` (`tools/il2cpp` Ghidra setup).
- **25° friction ulps**: vanilla itself differs per boot here (three boots, three paths): solver
  batching with other awake bodies, not a fork patch or a flag (docs/archive/physx/physx-stage10.md).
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
- **Contact gaps: closed** (§ Stage 4). Scaled tree meshes are exact. Capsules are exact under
  the centred-actor mapping. **Open: the broadphase pair set** (sleep step), see § Stage 4.
  The body-side capsule turn in `replay::shapes` still uses +½√2. No dropped body has a
  capsule yet.
- **Server impact of the road meshes** (`PhysicsWorld::from_map` adds `WRLD` parts as layer-16
  statics): § Server.
- **Multi-body piles**: scene history (co-batched awake bodies, RigidSim ID reuse), docs/archive/physx/physx-stage10.md;
  IDs recorded and forced, the wake-up narrowphase gap open: docs/archive/physx/physx-stage11.md.
- **Loaded saves**: a `.sav` has no velocities, wake counters or contact caches.
- **Callbacks**: OnCollisionEnter order drives merges and PhysicsEffects; pins stay until contacts match.
- **Build**: ~4 min cold C++ build; `rsf-physx` stays a standalone workspace (path deps on
  rsf-map and rsf-physics only), so master's build and the gate never compile it.

## Server

fix-physbake (merged here) puts format 04 on master: `colliders4.bin`, road meshes keyed per
map (`library::map_key`), loaded by the server. The earlier "regress identical" check
(9a44bbd) used the 1000/12345 roads against regress windows on the 2000/2026 bigmap, so it
proved nothing. The fix-physbake gate is the real measurement. Down rays onto the road hit our
`Road_Mesh` at vanilla's point bit for bit (terr-flat, `check::world`).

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

## Integration design

- **Ownership.** One `PxScene` (behind `rsf_physx::World`, `!Send`) lives on the sim thread as a
  non-send bevy resource. It is created at `ServerInit`, after the map, `colliders4.bin` and the
  save have loaded. The net thread never touches it. Raycasts stay on rsf-physics (its BVH is
  exact); PhysX only steps bodies.
- **Step.** A fixed 0.0625 s step (`Time.fixedDeltaTime`, 16 Hz), run inside the fixed-update
  schedule at vanilla's point: after RPCs and before entity network updates. It is accumulated
  on `Time.fixedTime`, not wall time, so replays stay lockstep.
- **Statics.** Terrain heightfield, map placements, world-generation meshes (`WRLD` for the
  loaded map key) and every entity's colliders go in with their Unity layer (`Shape::layer`),
  and the scene filter carries Unity's collision matrix. Ignored-layer pairs must stay
  broadphase pairs without contacts: PhysX's sleep threshold scales with the pair count
  (§ Stage 4). Entities are added and removed as they spawn and are killed.
- **Insertion order = vanilla spawn order.** Actors go in when the entity spawns (save load:
  save order; runtime: spawn order). Within an entity they follow collider order in the prefab.
  Piles depend on pair order, so order is part of the contract.
- **First bodies:** DroppedItem, PlayerCorpse/NPC corpses and backpacks (`item_physics/`).
  These are the single-body cases proven exact here. Vehicles, ragdolls and siege weapons
  keep their pins.
- **Save/load.** A `.sav` stores positions and rotations only. On load, a body is added asleep
  at its saved pose with zero velocity, as vanilla's `Rigidbody` starts after load. Wake
  counters and contact caches start fresh, as they do in vanilla.
- **Replay pins replaced.** The dropped-item, corpse and backpack rest-pose pins (`rsf.pins`
  item physics, `item_physics` hunt pins) go once a window's bodies replay bit-exact. Pins stay
  as a fallback per body type behind a flag until botfarm windows show no divergence.
  Vehicle rigid-body pose pins stay.
- **Risks.** Multi-body piles (pair order, untested). OnCollisionEnter ordering for merges and
  effects. The open AK/non-uniform-scale ulp gaps. Neighbouring vehicles/dynamics that we don't
  simulate yet (terr-flat-box). Broadphase pair-count parity for colliders we lack or add
  (`scene-diff` 45/101). The ~4 min C++ build moving into the server's build. Determinism
  across glibc/MSVC builds of PhysX itself (Linux vs Windows vanilla: unmeasured).

## Recommendation

**Go.** Every single-body mapping question that decides exactness is answered: mass frame, CCD
modes, terrain heightfield and mesh cooking. Do step 2's bake work next, then step 3.
