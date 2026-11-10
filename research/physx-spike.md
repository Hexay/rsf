# PhysX spike: vanilla-exact rigid bodies (2026-11-10, build 26139947)

Question: can real PhysX replace the replay pins for rigid bodies (dropped items, corpses, bags,
vehicles)? Short answer: **yes for single bodies against statics**. PhysX 4.1.2 built from
source reproduces vanilla's per-step poses bit for bit in 3 of 10 cases and to ≤ 0.1 mm in 6 more.

## Facts (with sources)

| Fact | Value | Source |
|---|---|---|
| Unity | 6000.3.15x1-13 (a91cf34396ee) | `UnityPlayer.so` strings, `globalgamemanagers` header |
| PhysX | **4.1.2**, Unity's fork "PhysX-Custom", statically linked | `mov edi, 0x04010200` (PX_PHYSICS_VERSION) ×6 in `UnityPlayer.so`; `/home/runner/work/PhysX-Custom/...` source paths |
| Compiler | clang 15.0.6 (Unity LLVM), LLD 15 | `.comment` of `UnityPlayer.so` |
| Reference | Linux UnityPlayer: botfarm, oracles and taps all run on this box | tools/vanilla-lib.sh |
| Fixed step | **0.0625 s** (16 Hz), maximumDeltaTime 0.125 | Bootstrap.cs:90-91; asset TimeManager says 0.03125 |
| Solver iterations | **3** pos / 1 vel (asset 6/1) | Bootstrap.cs:360 sets 3; runtime dump |
| Global settings | gravity −9.81, bounce threshold 2, sleep threshold 0.01, default contact offset 0.01, max depenetration 10, max angular speed 7, improvedPatchFriction off | DropOracle runtime dump (`Physics.*`) = DynamicsManager bytes |
| DynamicsManager (no type tree; offsets read by hand, consistent with the runtime dump) | broadphase 1 = MBP, world bounds centre (−1500,0,0) extents (6500,4000,5000), 16 subdivisions, friction type 0 = patch, solver type 0 = PGS, enhanced determinism 0, simulation mode FixedUpdate, autoSync on | `globalgamemanagers` class 55 |
| Contacts | **PCM**: SAT (legacy) diverges at the first contact in every case | spike variants |
| Default material | "Generic", static/dynamic friction 0.6, bounciness 0, combine Average | `globalgamemanagers.assets` PhysicMaterial path 8360 |
| autoSyncTransforms | off while running: ServerMgr calls `Physics.SyncTransforms()` once per update | ServerMgr.cs:988-998 |

What the server sets per body:
- **DroppedItem**: `AddComponent<Rigidbody>` at spawn (DroppedItem.cs:605), drag 0.1 / angular drag 0.1,
  ContinuousSpeculative, interpolation none, sleepThreshold max(0.05, global). Mass from the world
  model plus contents. Collider = the world model's (a BoxCollider in all 5 items tried). `Item.Drop`
  sets only the linear velocity. `SleepCheck` only acts on parented items. `ConVar.Physics.droppedmode`
  (ApplyDropped) has no callers.
- **Corpse**: BaseCorpse.SetupRigidBody (BaseCorpse.cs:195-257) adds a box 2× the ragdoll's primary
  collider, mass 10, damping 0.5/0.5, ContinuousSpeculative, linear Range(−1,1)+(0,1,0), angular Range(−10,10).
- **Bag** (item_drop_backpack): the prefab's own Rigidbody, ContinuousDynamic, damping 1/3, com (0, 0.125, 0).
- **Vehicles**: CarPhysics drives with `AddForceAtPosition`. WheelColliders (PhysX vehicle SDK)
  are used only for suspension and ground hits, with zero friction (CarPhysics.cs:177-178, 465, 807).

## Bindings

- `physx-sys` 0.4.x bundles EmbarkStudios' PhysX **4.1.1**; 0.5 and later wrap 5.x (0.11.5 = 5.1.3).
  Neither is 4.1.2. The `physx` crate wraps physx-sys.
- Used instead: `crates/rsf-physx`, NVIDIA's 4.1.2 (branch 4.1, `tools/physx-fetch.sh` into
  `out/physx/src`) compiled by `build.rs` with cc + clang behind a ~230-line C shim.
- Builds on this box without root. Cold build is ~4 min at -j 4, a no-op rebuild is instant.
- It is a standalone crate (own `[workspace]`), so master's build and the gate never compile it.

### Build
Flags: `-O3 -std=c++11 -msse2 -mno-fma -ffp-contract=off -fno-strict-aliasing`, NDEBUG,
PX_SUPPORT_PVD=0, DISABLE_CUDA_PHYSX. Every `.cpp` of the modules in `build.rs` is compiled (the same
set as PhysX's CMake lists). The `neon/` headers must stay off the include path.

## Spike

- Oracle: `tools/truth/src/DropOracle.cs`, run with `ORACLE=drop SERVER_DIR=<clone> PORT=29240 tools/physics-oracle.sh
  crates/rsf-physx/data/drop-cases.txt out/physx/drop-answers.txt` under `tools/locked.sh vanilla`.
  For each case it creates a static 40×1×40 BoxCollider at y 600 (flat, or tilted 15–25°) and spawns
  the body: a real `Item.Drop`, a real entity, or a bare Rigidbody with a box. It dumps the
  rigidbody, its colliders and materials, switches `Physics.simulationMode` to Script, and records
  pose, velocity, angular velocity and sleep state after every `Physics.Simulate(0.0625)`.
- Replay: `crates/rsf-physx/target/release/drop-spike out/physx/drop-answers.txt [--case X] [--trace]`
  builds the same scene from the dump: vanilla's mass, inertia, centre of mass, step-0 pose and
  velocities. It steps PhysX and compares every float bit for bit under several scene-flag variants.
- Mapping: MBP, PGS, patch friction, PCM, scene CCD on, wake-counter reset 0.4 s (PhysX default).
  ContinuousSpeculative maps to `eENABLE_SPECULATIVE_CCD` (1<<5).

Results (PCM + CCD; 96–128 steps each, 6–8 s; all bodies sleep within 13–27 steps):

| case | body | first differing step | end pos error | sleep step van/ours |
|---|---|---|---|---|
| rawbox-flat | bare box, drop | **none (bit-exact)** | 0 | 17/17 |
| rawbox-tumble | bare box, spin + throw | **none (bit-exact)** | 0 | 27/27 |
| item-rock | DroppedItem rock, thrown | **none (bit-exact)** | 0 | 19/19 |
| rawbox-tilt | bare box on 25° slope | 9 (50 ulp) | 8.7e-8 m | 14/14 |
| item-wood | DroppedItem, com ≠ 0 | 10 | 1.5e-8 m | 13/13 |
| item-stones | DroppedItem, com ≠ 0 | 9 | 1.5e-8 m | 13/13 |
| corpse | player_corpse (random launch) | 9 (28 ulp) | 1.3e-7 m | 19/19 |
| item-ak | DroppedItem, mass 3.5, thrown | 11 (108 ulp) | 3.8e-5 m | 26/26 |
| item-bandage | DroppedItem on 20° slope | 9 | 7.7e-5 m | 14/14 |
| backpack | ContinuousDynamic on 15° slope | 9 | 2.0e-2 m (max 0.15 m) | 20/17 |

- Free flight is bit-exact in every case.
- Where a difference appears, it starts at the first contact step. Apart from the backpack, the
  rotation error at the end rounds to 0.00°.
- SAT contacts instead of PCM: mm–cm off and up to 93° in rotation. Enhanced determinism,
  stabilization and friction-every-iteration change nothing for one body.
- A wake-counter reset of 20·dt moves the sleep step (ours 21 vs vanilla's 13–27), so the 0.4 s default is right.
- Every non-exact case except the backpack has a non-zero centre of mass or a tilted ground. The
  suspect is the cmass frame: Unity derives it with `updateMassAndInertia`, we set it from
  `rb.centerOfMass` / `inertiaTensorRotation` as read back. Next probe: let PhysX compute mass
  properties from the shapes and the density instead.
- Backpack: vanilla's contact starts a step earlier than our sweep CCD (`eENABLE_CCD`) or
  speculative CCD does. How Unity maps ContinuousDynamic onto PhysX flags is not known yet.

## Blockers and risks

- **Unity's fork**: unknown patches. In practice it matched upstream 4.1.2 bit for bit for boxes, PCM and the PGS solver.
- **Mass properties**: these need Unity's `updateMassAndInertia` path per prefab, not read-back values (see above).
- **Static scene**: statics must be inserted as PhysX shapes:
  - colliders.bin primitives and meshes; meshes need Unity's cooking flags (BV4 midphase, welding, cleaning);
  - terrain as a `PxHeightField` with heightScale 1000/32766 and PhysX's cell triangulation (PHYSICS.md § Terrain).
  Contacts against meshes and heightfields are untested here: all cases used box-on-box.
- **Multi-body piles**: PGS results depend on actor, shape and pair order. Vanilla's order is spawn
  order plus MBP pair order. Untested; this is where full exactness is least likely.
- **Loaded saves**: a `.sav` holds no velocities, wake counters or contact caches, so bodies woken from a load stay approximate.
- **Callbacks**: `OnCollisionEnter` order drives merges and PhysicsEffects; the replay pins for them stay until contacts match.
- **Vehicles**: custom CarPhysics forces on top of PhysX WheelColliders (the PxVehicle SDK). That
  is a port of its own, plus buoyancy and helicopter scripts. Out of scope for phase 1.
- **Build and threads**: the C++ build adds ~4 min cold to the server build. Keep PhysX on the sim
  thread, with no worker threads (deterministic, single scene).

## Integration estimate

1. Mass-property parity: shapes + density → `updateMassAndInertia`; a truth table of per-prefab rigidbody settings. 2–3 days.
2. Static scene: colliders.bin → PxShapes, terrain heightfield, mesh cooking parity. Oracle cases on terrain and meshes. 1 week.
3. Server integration:
   - an `rsf-physx` world resource;
   - a 16 Hz fixed step aligned with `Time.fixedTime`;
   - DroppedItem/corpse/bag bodies replacing `item_physics` spheres;
   - kinematic dynamic colliders (players, entities);
   - contact callbacks feeding merges and impacts;
   - replay pins kept as a fallback, per entity.
   About 1–2 weeks.
4. Piles and insertion order: measure on botfarm windows with `impacts` and `merges`. Open-ended.
5. Vehicles: separate project, 4–6 weeks or more.

## Recommendation

**Go, staged.** Single-body rigid physics is reachable bit-exact with stock PhysX 4.1.2 and Unity's
settings. That is the case behind most dropped-item, corpse and bag drift. Do steps 1–2 next, since
they are cheap and decide whether terrain and mesh contacts hold. Make the server depend on rsf-physx
only after those oracle cases are exact. Keep the pins for piles and vehicles until step 4 is measured.
