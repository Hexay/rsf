# Building stability (M3 W3)

`crates/rsf-server/src/stability/`: vanilla `StabilityEntity` over socket links between
building blocks. Citations are build 25902425 (`out/decomp/25902425/src/Assembly-CSharp/`):
StabilityEntity.cs, EntityLink.cs, EntityLinkEx.cs, Socket_Base.cs, ConstructionSocket.cs,
StabilitySocket.cs, NeighbourSocket.cs, CornerSocket.cs, ConVar/Stability.cs,
ServerBuildingManager.cs:148-158, SaveRestore.cs:353-405, Rust.Global/ObjectWorkQueue.cs, OBB.cs.

## Data model

| Piece | Where | Vanilla |
|---|---|---|
| `BlockDefs` (resource): prefab id → `BlockDef {stability, grounded, sockets}` | `defs.rs` | `PrefabAttribute.server.FindAll<Socket_Base>(prefabID)`, `StabilityEntity.grounded` |
| `building::socket_def::Socket` (shared with placement: `BlockDef.sockets` and `Construction.sockets` are one `Arc`) — `kind` (class + fields; `type_tag` = `cachedType`), `male`/`female`/`female_no_stability`/`monogamous`, `position`/`rotation` (`worldPosition`/`worldRotation`, prefab-root relative), `select()`, `support()` | `building/socket_def.rs` | `Socket_Base` and subclasses |
| `Links` (component): `links[i]` ↔ `def.sockets[i]`, each a list of `(Entity, socket index)`; `linked_to_neighbours` | `links.rs` | `BaseEntity.links`, `EntityLink.connections` |
| `Stability` (component): `cached_stability`, `cached_distance_from_ground`, `supports`, `strikes`, `dirty`, `grounded` | `check.rs` | `StabilityEntity` fields |
| `StabilityQueues` (resource): check queue of entities, surroundings queue of AABBs, each FIFO + "queued once" set | `queue.rs` | `stabilityCheckQueue`, `updateSurroundingsQueue` |
| `StabilityConvars` in `ServerConfig::stability` | `convars.rs` | `server.stability`, `stability.*` (defaults from convars.json) |

Sources: `<rsf.truth>/building.json` `constructions[].sockets` (tools/truth BuildingDump:
`Construction.allSockets`, every field), parsed once by `building::source::BuildingSource` for
both placement and stability (`building::load::from_config` / `load_both`), and entities.json
`fields.grounded` / `typeChain` (`BlockDefs::from_source`). Socket order is the dump's
(`GetComponentsInChildren`), taken to be `FindAll`'s order [inferred]; placebake's lists match it
on all 582 baked prefabs. `OBB.Intersects` is `rsf_physics::vanilla::Obb::intersects`. A block
entity needs `Networkable`, `Transform` (position, Euler rotation) and a prefab in `Prefabs` with
`bounds` (components.json).

`fixture.rs` is a hand-copied subset (square foundation, wall, floor; only the sockets that
carry stability between them) for tests without `out/`; `tests::stability_vanilla` (ignored,
`RSF_TRUTH=<dir>`) checks it equals the dump and that the full socket lists give the same values.

## Hooks for placement (W2)

| When | Call | Vanilla |
|---|---|---|
| a block spawned | `crate::lifecycle::server_init(world, e)` (calls `stability::server_init`) | `BaseEntity.InitShared` → `InitEntityLinks`; `StabilityEntity.ServerInit` → `UpdateStability` |
| right after that, in DoPlace | `stability::update_surrounding_entities(world, e)` | `Planner.SpawnConstruction` (Planner.cs:499-503) |
| grade change (`building::hammer::change_grade_and_skin`) | `stability::update_surrounding_entities(world, e)` | `BuildingBlock.ChangeGrade` |
| rotation / move (`building::hammer::do_rotation`) | `stability::refresh_entity_links(world, e)` then `update_surrounding_entities` | `BuildingBlock.DoRotation` |
| destroyed (any kill, demolish, damage) | nothing: `Links`' `on_remove` hook | `StabilityEntity.DoServerDestroy` (`UpdateSurroundingEntities`) + `FreeEntityLinks` |
| snapshot | nothing: `entity::save::save` calls `stability::save` | `StabilityEntity.Save`: `stabilityEntity {stability, distanceFromGround}` |

A prefab with no `BlockDef` is ignored by all of these. Links are made lazily, as vanilla: a
block links to its neighbours (both ways) on its first check (`GetEntityLinks` →
`LinkToNeighbours`); grounded blocks never link themselves, their neighbours link to them.

## Algorithm

- **Links** (`LinkToNeighbours`/`LinkToEntity`): candidates are socketed entities whose world
  bounds touch the sphere (bounds centre, `|extents| + 1`), in net id order (vanilla: the
  physics overlap's order, colliders ≈ bounds). `Links::reach` rules most out by position alone,
  a load looks them up by cell (`near.rs`); neither changes the result. Every free socket pair that `CanConnect` links
  both ways; monogamous sockets hold one connection. `IsCompatible`: one side male, one side
  female, the same class; construction sockets also equal non-None `socketType` and `blockType`.
  `ConstructionSocket.CanConnect`: pivots ≤ 0.02 m, forwards ≤ 2° (either sign for a male+female
  socket); `StabilitySocket`/`NeighbourSocket`: select OBBs intersect (`OBB.Intersects` ported);
  `CornerSocket`: both; others: compatibility only.
- **Supports** (`InitializeSupports`, once): every male `StabilitySocket`/`ConstructionSocket`
  link with its socket's `support` (wall-male 0.7, wall side 0.1, floor edge 0.25). A support's
  entity is the connected stability entity nearest the ground, skipping the caller and
  `femaleNoStability` sockets.
- **Values**: `SupportValue = clamp01(Σ CachedSupportValue(support, ignore self) × factor)`,
  `CachedSupportValue` = the same over the support's own supports' `cached_stability`;
  distance = min(support's one-level look-ahead + 1). Grounded: 1 / 1. Mono sums wide
  (`num = (num as f64 + v as f64 × f as f64) as f32`).
- **StabilityCheck**: a change (> `stability.accuracy`) or a new distance → dirty, wake the
  stability entities on its female links, queue itself again; an unchanged check of a dirty
  block sends a network update. Below `stability.collapse` (0.05): re-queue up to
  `stability.strikes` (10) times, then `Kill(DestroyMode.Gib)` (EntityDestroy mode 1 then 0).
- **Timing**: `stability::cycle` runs every frame in `Inbound` after the packet dispatch
  (ServerMgr.Update: `Net.sv.Cycle` then `BuildingManager.server.Cycle`): the check queue, then
  the surroundings queue (`NotifyNeighbours`: a direct `StabilityCheck` on every stability entity
  within `|extents| + 1` of the destroyed/placed bounds). Jobs queued by a job run in the same
  pass (`while (queue.Count > 0)`), so strikes run back to back. Vanilla's wall-time budgets
  (9 ms / 3 ms) are replaced by `MAX_JOBS_PER_RUN` (100 000), never reached by a real base.

Consequences the tests pin (fixture and real dump agree):

| Case | Result |
|---|---|
| foundation | 1.0, distance 1 |
| wall on foundation | 0.7 (0.699999988), distance 2 |
| stacked walls | 0.7ⁿ: 0.49, 0.343 …; the 9th (0.0404) dies in the frame it is placed |
| floor on two opposite walls | 0.25 × 0.7 × 2 = 0.35, distance 3 |
| two walls at a corner | 0.7 + 0.1 × 0.7 = 0.77 each |
| foundation killed under a 2-wall tower | frame F: wall 1 at 0 / `int.MaxValue`, strike 1; frame F+1: both killed, lowest first |
| `stability.strikes 0` | both walls die in frame F (the dead wall's bounds job runs in the same pass) |
| `server.stability 0` | no checks run (placed blocks stay at 0), nothing collapses |

## Save

`lifecycle::init_restored` runs under `LoadingSave` (`Rust.Application.isLoadingSave`): restored
blocks load `stabilityEntity` (non-positive → 0 / `int.MaxValue`) and queue no check; then
`stability::init_restored` ports `SaveRestore.InitializeEntityLinks` (relink every socketed
entity, net id order) and `InitializeEntitySupports`. The m2 save
(`out/m2/proceduralmap.1000.12345.289.sav`) holds no building blocks, so there is no vanilla
golden; a synthetic save is tested instead.

A child has full stability from its parent and no supports of its own (`ForceChildFullStability`,
`AllowInitChildSupports`; PlayerBoat's overrides differ): a shelter's door, a door on a vehicle.

## Not ported

The elevator socket's physics clearance check, other entities' `OnPhysicsNeighbourChanged` (deployable
ground checks, `DestroyOnGroundMissing`), surroundings jobs for non-socketed combat entities'
deaths (`BaseCombatEntity.UpdateSurroundingsOnDestroy`), wallpaper re-checks, skins.
