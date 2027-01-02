# rsf-physics — server physics queries

Our own query engine: terrain heightfield, static prefab colliders in a BVH, dynamic entity colliders in a
hash grid, Unity layer masks; every tree node knows the layers below it, so a query passes over what it can't see
(`bvh/masks.rs`, `pruner_b2`; what a fill costs: rsf-server `tests/fill_cost.rs`); rigid bodies in `rigid.rs` and rsf-physx (docs/server/PHYSX.md).

| Section | Where |
|---|---|
| API, pipeline, installing a bake, scene dump, load-time destroys | here |
| Semantics: triggers, door groups/poses/sweeps, bone parts, target and crane poses, PCM flags | SEMANTICS.md |
| Linux oracle, sphere sweeps (meshes, convex, capsules), exact ties, dropped bodies, open questions | ORACLE.md |
| Native oracle (terrain, box, forces, ClosestPointOnBounds), pruner order, static tree bounds | NATIVE-ORACLE.md |

RigidSim/actor order: give our scene vanilla's actor set and creation order; never force recorded actor ids or pair/constraint order. Legacy exception: item_physics/physx/ids.rs forces recorded rids in wall-clock replay windows only (TODO(exact)); it must stay off in det entries.

## API (`crates/rsf-physics`)

| Item | What |
|---|---|
| `PhysicsWorld::from_map(&Map, &ColliderLibrary)` | terrain + every `.map` placement's colliders (World.cs:529) |
| `raycast` / `raycast_all` | `Physics.Raycast(All)`; direction normalised as `new Ray` does |
| `raycast_backfaces` | `raycast` under `queriesHitBackfaces`: non-convex meshes hit on either side (`intersectRayTriangle<false>`), normal = the face's own (along the ray on a back face); `AntiHack.IsInsideMesh` |
| `spherecast` / `spherecast_all` | `Physics.SphereCast(All)` |
| `box_cast` / `box_cast_all` | `Physics.BoxCast(All)`: meshes by PhysX's SAT `triBoxSweepTestBoxSpace` (back faces culled, shrinking reach); boxes, spheres, capsules, hulls, heightfield triangles by GJK advancement (~1e-5, not bit-exact); a collider overlapped at the start is not reported |
| `overlap(&Volume)`, `check(&Volume)`, `check_sphere/capsule/box` | `Physics.Overlap*` / `Check*` |
| — a box against a box | PhysX's `Gu::intersectOBBOBB`, the query's box first (the order changes answers at a touch). Checked against the library, directly and through a scene: `cargo test --release --manifest-path crates/rsf-physx/Cargo.toml --test obb_obb`; its order-dependent cases are `crates/rsf-physics/tests/data/obb_obb.txt` (rewrite: `OBB_TABLE=<path>`) |
| `add_dynamic` / `set_dynamic_geom` / `remove_dynamic` | entity colliders (resource nodes, player capsules); generational handles |
| `ColliderLibrary::instantiate(prefab, pos, rot, scale, owner, &mut out)` | a prefab's colliders at an entity's transform, for `add_dynamic` |
| `terrain_height` / `terrain_normal` | `TerrainHeightMap.GetHeight/GetNormal` ports |
| `game::GamePhysics` | `Trace`, `TraceAllUnordered`, `Verify`, `LineOfSight(Radius)`, `CheckSphere/Capsule`, `HandleIgnoreCollision`, `TestOuterBounds` (GamePhysics.cs:795–1429) |
| `vanilla::{Obb, distance2}` | Rust.Global `OBB` (managed, Mono-wide) and `GJK.Distance2` (Burst f32) |
| `layers::{layer, mask}` | Unity layer indices and `Rust.Layers` masks verbatim |

`PhysicsWorld` is `Send + Sync`: queries take `&self`; dynamic edits take a short `RwLock` write.
`QueryFilter { mask, ignore_owner }` — `ignore_owner` is `GamePhysics.Verify`'s `ignoreEntity`.
Trigger colliders sit in their own set, seen only by a filter with `hit_triggers` (SEMANTICS.md,
Triggers); terrain-ignore volumes and Prevent_Building colliders also keep their side lists.

## Pipeline

```
rsf-physics bake --install C:\rust-builds\staging-26139947 --map out/m2-26139947/proceduralmap.1000.12345.289.map \
    --stringpool out/truth/26139947/stringpool.json --out out/physics/26139947/colliders5.bin \
    --scene <map>=out/physics/26139947/scene.<size>.<seed>.txt …  # task physics:bake (after physics:scene)
rsf-physics bench --map <map> --library out/physics/26139947/colliders5.bin
rsf-physics sample --map <map> --library <bin> --out probes.bin
SERVER_DIR=<install clone> tools/locked.sh vanilla tools/physics-oracle.sh probes.bin answers.bin   # Linux
rsf-physics compare --map <map> --library <bin> --probes probes.bin --answers answers.bin [--dump d.tsv]
```

`sample --siege` adds the siege-weapon sweeps (mask 1503731969: r 0.05 down 2 m, r 0.5 down 1 m,
r 0.05 level); `sample --capsules` sweeps aimed at static capsules (ORACLE.md § Sphere sweeps). `compare`
buckets by query kind × what vanilla hit (terrain / other / none).

`bake` reads `Bundles/shared/*.bundle` (not preloads) and `Bundles/maps/maps.bundle` in place
through rsf-assets' mmap reader (every block is stored; no unpack cache). It walks each
placed prefab's hierarchy for enabled Box/Sphere/Capsule/MeshColliders (triggers to the `.trig`
sidecar, SEMANTICS.md) and their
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
(`task physics:bv4`; 05's equals 04's). Sidecars beside it (`.trig`, `.wvis` (`WaterVisibilityTrigger`s, `library/water_ignores.rs`), `.root`, `.door`, `.dorl`, `.bone`, `.targ`, `.dswp`, `.crn`, `.cinf` (Prevent_Building colliders' `ColliderInfo.flags`, `library/prevent.rs`), `.iwck` (which of them `WireTool` ignores)) carry
data older readers ignore, so they add to a format without bumping it (SEMANTICS.md).
`.surf` (`library/surfaces.rs`) holds each solid's PhysicMaterial name, which `VehicleTerrainHandler` asks for. It names
the parts by index, so it carries a hash of them (`rsf-physics libdiff` prints it); on another one the loader warns and
leaves every name "", and vehicles then grip rock and concrete as they do soil. Rebake it with the colliders.
`.biom` (`library/biome_visuals.rs`) holds each `BiomeVisuals`' inactive variants: a placement
keeps the variant for `TerrainMeta.BiomeMap.GetBiomeMaxType` at the component (or `OverrideBiome`)
from the map's own biome layer (`rsf_map::biome_max_type`). Its meshes join the library's after
`colliders5.bin`'s, so the `.bv4` cooked with a `.biom` covers them. No `.biom`: every placement
keeps the asset's variant.
`.hull` (`library/hulls.rs`, `task physics:hulls`, ORACLE.md § Convex cooking) holds the hull PhysX has for each convex
mesh of the library and its sidecars, by mesh content; rays at a convex collider are clipped against its planes. A mesh
without an entry, or no `.hull` at all: the planes `mesh/hull.rs` works out, which lie up to metres off on a few
meshes. After the hulls it holds what PhysX's GJK reads beside them (`mesh/cooked.rs`: `mInternal`'s extents and the
hill-climbing tables of hulls over 32 vertices): with it sphere, capsule and box sweeps and overlaps,
closest points and trigger pairs run PhysX's own loops (`mesh/convex_query.rs`, NATIVE-ORACLE.md § Convex queries),
without it, and between two hulls, our GJK over the mesh's own vertices. Rebake it with the colliders and after `.togl` and `.biom`.
`.togl` (`library/toggled_parts.rs`, `rsf-physics toggles`, `tools/bake-all.sh`) lists, per GameObject a server-side
`EntityFlag_Toggle` on the entity's root switches, the library parts under it, and holds the solids of one the
prefab stores inactive; its meshes come last, a `.bv4` older than it lacks their trees. The server uses it for
prefabs without a Rigidbody (`entity/flag_colliders.rs`, exceptions there); no `.togl`: they keep the prefab's state.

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
