# Building placement (M3 W2)

`crates/rsf-server/src/building/`: the building planner's `DoPlace` with vanilla's socket and
placement rules, building blocks and deployables as entities, `BuildingManager` buildings.
Citations: build 25902425 (`out/decomp/25902425/src/Assembly-CSharp/`): Planner.cs,
Construction.cs, Socket_*.cs, ConstructionSocket.cs, SocketMod_*.cs, DeployVolume*.cs,
BuildingProximity.cs, BuildingBlock.cs, DecayEntity.cs, ServerBuildingManager.cs,
GrowableEntity.cs, Rust.Global/OBB.cs. Stability and the socket link graph are W3's
(docs/server/STABILITY.md); hammer upgrade/rotate/demolish is W4.

## Data

| Source | What | Read by |
|---|---|---|
| `<rsf.truth>/building.json` (truth extractor) | `Construction` fields, grades (health, `CostToBuild`, skin prefab), grade assets (`baseCost`), sockets | `building::load` (and W3's `BlockDefs`) |
| `<rsf.truth>/items.json` | `ItemModDeployable.entityPrefab` per item | `load::item_deployables` |
| `out/building/<build>/placement.json` (`task building:bake`, tools/placebake) | per construction prefab: sockets with their `SocketMod`s (root-space pose, grouping), `DeployVolume`s (shape, layers, entity lists resolved to prefab ids), `BuildingProximity` points, `DeployShell`, `Deployable` (place effect, `setSocketParent`, `wantsInstanceData`), root entity (type, layer, `grounded`, bounds, door flags) | `building::load_bake` |
| `out/physics/<build>/colliders.bin` | grade skin prefabs' colliders (e.g. `foundation.twig.prefab`): the bake's `--entity-prefixes` include `assets/prefabs/building core/`, `building/door.hinged/`, `deployable/tier 1 workbench/`, `plants/` | `building::spawn` |

placebake reads the install's bundles with rsf-assets (`--bundles <install>/Bundles`): 582 of
building.json's 585 prefabs (3 RectTransform-rooted UI prefabs skipped), in under a second; its
socket poses equal building.json's on 1290 of 1292 sockets (< 1e-4; the two others are the legacy
shelter's nested door controllers). `+rsf.building <path>` (default
`out/building/25675327/placement.json`; `none`, or the default file missing, disables building:
`DoPlace` toasts "Couldn't find construction").

## Data model (for W3/W4)

| Type | Where | Vanilla |
|---|---|---|
| `BuildingDefs` (resource): prefab id → `Arc<Construction>`, grade assets, item → deployable | `defs.rs` | `PrefabAttribute.server.Find<Construction>` |
| `Construction`: flags, `grades: Vec<ConstructionGrade>` (first = `defaultGrade`), `sockets: Vec<Socket>`, `volumes`, `proximities`, `has_shell`, `deployable`, `bounds`, `layer`, `grounded`, `entity_type` | `defs.rs` | `Construction` + the prefab's attributes |
| `ConstructionGrade {grade, skin, asset, max_health, cost, skin_prefab}`; `GradeAsset {name, grade, skin, base_health, base_cost}` | `defs.rs` | `ConstructionGrade`, `BuildingGrade` |
| `Socket {name, kind: SocketKind, male, male_dummy, female, female_dummy, female_no_stability, monogamous, position/rotation (root space), local_position/rotation, select_center/size, mods}`; `SocketKind` per subclass with its fields (`ConstructionSocketDef {socket_type, block_type, rotation_degrees, …, support}`) | `socket_def.rs` | `Socket_Base` and subclasses |
| `SocketModDef {kind: ModKind, position, rotation, local_*, grouping, failed_phrase}` | `socket_def.rs` | `SocketMod_*`, `SocketGrouping` |
| `Placed {construction, flags, owner, skin, stop_demolishable_at, stop_rotatable_at}` (component) | `block.rs` | `BaseEntity.flags/OwnerID/skinID`, the 600 s demolish/rotate invokes |
| `Block {grade, skin, model_state}` (component) | `block.rs` | `BuildingBlock` (W4's `ChangeGrade` sets `grade` and swaps the skin colliders) |
| `Decay {building_id, time_placed}` (component; removal leaves the building and re-checks the split) | `block.rs` | `DecayEntity` |
| `BuildingManager` (resource): `max_id`, `buildings: id → decay entities` | `manager.rs` | `ServerBuildingManager` |

`Construction.sockets[i]` is W3's `BlockDef.sockets[i]` and `Links.links[i]` (both in
building.json order): socket compatibility, `CanConnect`, `OBB.Intersects`, occupancy
(`Links::is_occupied`) and the merge/split traversal all use W3's types. Unify later: one loader
filling both `BlockDefs` and `BuildingDefs` from building.json, and one `Socket` type.

Snapshot: `building::save` (called from `entity::save::save`) writes `baseEntity.flags/skinid`,
`decayEntity {buildingID}`, `buildingBlock {model, grade, wallpaperHealth -1/-1}`,
`growableEntity`, `door`, `workbench`; health is the `Restored` mirror (`combat::hurt`'s
convention); `stabilityEntity` is W3's.

## Flow

`DoPlace` (rpc_router, on a `Held` planner): `IsActiveItem`, `CanInteract`, the `CreateBuilding`
(a decode failure kicks "RPC Error in DoPlace") → `Planner.DoBuild(CreateBuilding)`: construction
by `blockID`, `CanAffordToPlace` (else `Client_OnRepairFailedResources` with the cost),
`TriggeredMovementAntiHack`, deployable match (item's `ItemModDeployable` vs the construction's
`Deployable`), entity-relative values to world space, `FindSocket` by pooled socket name, door
target, `ShouldParent` distance → `DoBuild(Target)`: female/occupied/on-terrain socket gates,
`HasLineOfSight` (unless alternative LOS points), `Construction.UpdatePlacement` → each male socket
whose `TestTarget` passes: `DoPlacement` (Socket_Terrain, Socket_Free(+Snappable), ConstructionSocket
with rotation steps and restricted angles, Socket_Specific, base), `CheckSocketMods` (TerrainCheck,
Grouping, AngleCheck, SphereCheck, AreaCheck, InWater, PlantCheck, BuildingBlock, EntityCheck,
Inside), `TestPlacingThroughRock`, through-wall / alternative LOS, `TestPlacingCloseToRoad`, door
target, reach (`maxplaceDistance + 1`), `DeployVolume.Check`, `BuildingProximity.Check` → spawn
(`SpawnConstruction`: grade, health, owner, flags, `AttachToBuilding` + `CheckMerge`, W3's
`server_init` + `UpdateSurroundingEntities`, frame_place / `Deployable.placeEffect`) →
`PayForPlacement` (`Take` per cost with `note.inv itemid -amount`, or `UseItem` of the deployable).
Failures toast `gametip.showtoast_translated 5 token english False` and log at debug under
`rsf_server::validate`. Gathered items now get their held entity (`ItemManager.Create`), so a
picked seed is a planner; `RPC_RequestQualityUpdate` answers with zero qualities.

## Results (2026-10-19, staging 25675327)

- `tests::building` / `tests::building_deploy` (fixture `tests/data/building_fixture.json`, a
  trimmed dump + bake subset; synthetic slope, box skin colliders): foundation on terrain (pose,
  grade, 10 hp, building 1, Reserved2, wood −50, frame_place, skin collider hit, W3 stability 1),
  wall on a foundation socket (pose, building 1, link, stability 0.7, socket occupied on a second
  try), through rock, overlapping, unaffordable, workbench on a slope, door in a doorway, seeds
  (one per spot), merge of two buildings by a middle foundation and split on its removal.
- `tests::building_vanilla` (ignored; `RSF_TRUTH/MAP/SAVE/COLLIDERS/BUILDING`): the corpus
  session's three `CreateBuilding`s on the real map, save, colliders and placement data. The
  foundation equals vanilla's spawn (position exact, yaw 301.5258 within 1e-3, flags 256, 10 hp,
  twig, building id 1, `note.inv -151838493 -50`, 480 → 430 wood); both hemp seeds land on
  vanilla's position and rotation (within 1e-2°).
- `task replay` of `out/corpus/2026-10-19-vanilla-gather-realclient` (replay pins now also spawn
  the collectibles the player picked up, so the seeds exist): both seed DoPlaces match vanilla
  (spawn hemp.entity, plantseed effect, held entity destroyed twice, belt update); life 1's differs
  only by vanilla re-sending the unchanged belt 0.1 s later (allow-listed). The foundation DoPlace
  stays unmapped (~): its building plan comes from `craft.add` (W1).

## Not ported

Building privilege / tool cupboards and `IsBuildingBlocked` (M4: always allowed),
`TestIsBuildingInsideSomething` (`IsInsideMesh` needs back-face raycasts), tiered deployable
upgrades (`DoUpgrade`), parenting deployables to their socket entity (`setSocketParent`),
`Socket_Free_Snappable`'s shift snapping, `IPlacementDirectionProvider` snaps, `deployOffset`,
`holdToPlaceDuration`, sleeping-bag limits, boats/deep sea/tutorial/creative branches, bones
(`parentToBone`), ColliderInfo flags / tags / monument membership of colliders (DeployVolume and
TerrainCheck treat every collider as untagged and outside monuments), water beyond the ocean at
rest, conditional models (`modelState` 0), growable genes' plant weights and the quality/growth
model, workbench upgrades and storage, high-wall nearby-block rule.
