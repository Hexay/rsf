# rsf-physics — server physics queries

M2 workstream W3 (docs/design/M2.md): our own query engine — no rigid bodies. Terrain heightfield,
static prefab colliders in a BVH, dynamic entity colliders in a hash grid, Unity layer masks.

## API (`crates/rsf-physics`)

| Item | What |
|---|---|
| `PhysicsWorld::from_map(&Map, &ColliderLibrary)` | terrain + every `.map` placement's colliders (World.cs:529) |
| `raycast` / `raycast_all` | `Physics.Raycast(All)`; direction normalised as `new Ray` does |
| `spherecast` / `spherecast_all` | `Physics.SphereCast(All)` |
| `overlap(&Volume)`, `check(&Volume)`, `check_sphere/capsule/box` | `Physics.Overlap*` / `Check*` |
| `add_dynamic` / `set_dynamic_geom` / `remove_dynamic` | entity colliders (resource nodes, player capsules); generational handles |
| `ColliderLibrary::instantiate(prefab, pos, rot, scale, owner, &mut out)` | a prefab's colliders at an entity's transform, for `add_dynamic` |
| `terrain_height` / `terrain_normal` | `TerrainHeightMap.GetHeight/GetNormal` ports |
| `game::GamePhysics` | `Trace`, `TraceAllUnordered`, `Verify`, `LineOfSight(Radius)`, `CheckSphere/Capsule`, `HandleIgnoreCollision`, `TestOuterBounds` (GamePhysics.cs:795–1429) |
| `vanilla::{Obb, distance2}` | Rust.Global `OBB` (managed, Mono-wide) and `GJK.Distance2` (Burst f32) |
| `layers::{layer, mask}` | Unity layer indices and `Rust.Layers` masks verbatim |

`PhysicsWorld` is `Send + Sync`: queries take `&self`; dynamic edits take a short `RwLock` write.
`QueryFilter { mask, ignore_owner }` — `ignore_owner` is `GamePhysics.Verify`'s `ignoreEntity`.
Triggers are never in the world (every vanilla gameplay query passes `QueryTriggerInteraction.Ignore`),
except two side lists: terrain-ignore volumes and Prevent_Building colliders (§ Semantics).

## Pipeline

```
rsf-physics bake --install C:\rust-builds\staging-26139947 --map out/m2-26139947/proceduralmap.1000.12345.289.map \
    --stringpool out/truth/26139947/stringpool.json --out out/physics/26139947/colliders.bin  # task physics:bake
rsf-physics bench --map <map> --library out/physics/26139947/colliders.bin
rsf-physics sample --map <map> --library <bin> --out probes.bin
pwsh tools/physics-oracle.ps1 -Probes probes.bin -Answers answers.bin   # boots staging (background)
rsf-physics compare --map <map> --library <bin> --probes probes.bin --answers answers.bin
```

`bake` reads `Bundles/shared/*.bundle` (not preloads) and `Bundles/maps/maps.bundle` in place
through rsf-assets' mmap reader (every block is stored; no unpack cache). It walks each
placed prefab's hierarchy for enabled, non-trigger Box/Sphere/Capsule/MeshColliders and their
GameObject layer, storing each collider's local TRS chain. Ids → paths come from the truth dump's
`stringpool.json`. Bake is build-pinned like the proto codecs: re-bake per game build (and map:
26139947's 1000/12345 world differs from 25675327's; 26139947 bake: 1929 prefab ids, 1435 with
colliders, 3316 meshes, 96 s).
`--entity-prefixes a/,b/` also bakes every pooled `.prefab` path under those prefixes — runtime
entities the server spawns (autospawn, radtown, player, orebonus, burlap sack), used as dynamic
colliders; rsf-server's bake passes them (docs/server/GATHER.md). `--entities <truth entities.json>`
adds every networked entity prefab (misc deployables such as the confetti cannon, vehicles, crates,
animals; `--skip-prefixes` leaves some out); 26139947 with both: 4985 ids, 3056 with colliders, 67 MB.

## Semantics worth knowing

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
  native `CalculateGlobalPosition` spelling. `lossyScale` is the product of local scales (no shear).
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
- **Unity starting-inside rule.** A ray starting inside a collider, or a sweep starting in overlap,
  does not hit it. The terrain overlaps only where a volume meets its surface (no thickness).
- **Narrowphase.** Mesh raycasts are the PhysX 4.1 BV4 port (bit-exact; ties on the lower
  triangle ordinal reproduce the brute force through the BVH). Primitives are analytic; sweeps,
  convex meshes and overlaps use a generic f32 GJK (not PhysX-exact).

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
    Seeding our tick baseline with that aim gave 47/122, but it is not in: a nonzero tick aim
    also lands in our player `Transform.rotation`, pitch included (`entity/tick.rs`; vanilla
    resets `transform.rotation` to identity). That costs extra AntiHack `too_far` rejections in
    regress (combat2-eats-s18 107→124 differ, siege-wire-s4 175→182). Fix the rotation first.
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

- Missing geometry, largest first in `compare`: the runtime road meshes (`Road 0/Road Mesh`,
  built from `.map` paths, not prefabs), dive-site `junkpile_base`, harbor
  `terrain_helper_fix…`. Likely runtime-generated or runtime-enabled colliders; not baked yet.
- Terrain hits differ by >1 cm on 24 probes: PhysX heightfield cell diagonal and i16 quantisation
  are modelled (diagonal (x,z)–(x+1,z+1)), not transcribed.
- Bit-exact distances on composed poses (3 %): lossyScale and the shape-local pose PhysX holds for
  child colliders are approximated; the BV4 path itself is exact.
- Not modelled: `WaterSystem.Trace` (water bit in Trace), terrain/water ignore volumes
  (`TerrainCollisionTrigger`, a `GamePhysics::terrain_ignore` hook exists), deep sea,
  `ValidBounds.worldBounds` (pass `outer_bounds`), entities nested in monument prefabs (may
  double up with W1's `.sav` entities).
- The staging boot uploads the map to Facepunch's map cache, as every vanilla boot does.
