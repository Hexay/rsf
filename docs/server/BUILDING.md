# Building placement (M3 W2)

`crates/rsf-server/src/building/`: the building planner's `DoPlace` with vanilla's socket and
placement rules, building blocks and deployables as entities, `BuildingManager` buildings.
Citations: build 25902425 (`out/decomp/25902425/src/Assembly-CSharp/`): Planner.cs,
Construction.cs, Socket_*.cs, ConstructionSocket.cs, SocketMod_*.cs, DeployVolume*.cs,
BuildingProximity.cs, BuildingBlock.cs, DecayEntity.cs, ServerBuildingManager.cs,
GrowableEntity.cs, Rust.Global/OBB.cs. Stability and the socket link graph are W3's
(docs/server/STABILITY.md); the hammer (W4, § Hammer) cites BuildingBlock.cs, DecayEntity.cs,
ConstructionGrade.cs, ConVar/Decay.cs.

## Data

| Source | What | Read by |
|---|---|---|
| `<rsf.truth>/building.json` (truth extractor) | `Construction` fields, grades (health, `CostToBuild`, skin prefab), grade assets (`baseCost`, `alwaysUnlock`), sockets (every field) | `building::source` — parsed once for `BuildingDefs` and W3's `BlockDefs` |
| `<rsf.truth>/items.json` | `ItemModDeployable.entityPrefab` per item | `load::item_deployables` |
| `out/building/<build>/placement.json` (`task building:bake`, tools/placebake) | per construction prefab: each socket's `SocketMod`s (root-space pose, grouping, a phrase's `english` looked up by its token; attached to building.json's socket of the same name), `DeployVolume`s (shape, layers, entity lists resolved to prefab ids), `BuildingProximity` points, `DeployShell`, `Deployable` (place effect, `setSocketParent`, `wantsInstanceData`), root entity (type, layer, `grounded`, bounds, door flags) | `building::load_bake` |
| `out/physics/<build>/colliders5.bin` `PRVB` section | the map's Prevent_Building (layer 29) colliders, triggers included, with their `PreventBuildingMonumentTag` monument name (docs/physics/PHYSICS.md); entity prefabs' own (e.g. the halloween portal's 15 m sphere) placed with the entity | `building::volume` via `PhysicsWorld::prevent_building` and `building::entity_prevent` |
| `out/physics/<build>/colliders5.bin` | grade skin prefabs' colliders (e.g. `foundation.twig.prefab`): the bake's `--entity-prefixes` include `assets/prefabs/building core/`, `building/door.hinged/`, `deployable/tier 1 workbench/`, `plants/` | `building::spawn` |

placebake reads the install's bundles with rsf-assets (`--bundles <install>/Bundles`): 582 of
building.json's 585 prefabs (3 RectTransform-rooted UI prefabs skipped), in under a second; its
socket poses equal building.json's on 1290 of 1292 sockets (< 1e-4; the two others are the legacy
shelter's nested door controllers). 26139947: 585 of 588 (3 DLC decor prefabs — gold frame xxl,
wanted poster 2, latex balloon — fail as "Transform decoder given class 224", i.e. RectTransform
inside). `+rsf.building <path>` (default `out/building/26139947/placement.json`; `none`, or the
default file missing, disables building: `DoPlace` toasts "Couldn't find construction").

## Data model (for W3/W4)

| Type | Where | Vanilla |
|---|---|---|
| `BuildingDefs` (resource): prefab id → `Arc<Construction>`, grade assets, item → deployable | `defs.rs` | `PrefabAttribute.server.Find<Construction>` |
| `Construction`: flags, `grades: Vec<ConstructionGrade>` (first = `defaultGrade`), `sockets: Vec<Socket>`, `volumes`, `proximities`, `has_shell`, `deployable`, `bounds`, `layer`, `grounded`, `entity_type` | `defs.rs` | `Construction` + the prefab's attributes |
| `ConstructionGrade {grade, skin, asset, max_health, cost, skin_prefab}`; `GradeAsset {name, grade, skin, base_health, base_cost, always_unlock}`; `BuildingDefs::cost_to_build(c, g, from, convar)` | `defs.rs` | `ConstructionGrade` (`CostToBuild(fromGrade)`), `BuildingGrade` |
| `Socket {name, kind: SocketKind, male, male_dummy, female, female_dummy, female_no_stability, monogamous, position/rotation (root space), local_position/rotation, select_center/size, mods}`; `SocketKind` per subclass with its fields (`ConstructionSocketDef {socket_type, block_type, rotation_degrees, …, support}`); the one socket model: `Construction.sockets` and W3's `BlockDef.sockets` are the same `Arc` | `socket_def.rs` | `Socket_Base` and subclasses |
| `SocketModDef {kind: ModKind, position, rotation, local_*, grouping, failed_phrase}` | `socket_def.rs` | `SocketMod_*`, `SocketGrouping` |
| `Placed {construction, flags, owner, skin, stop_demolishable_at, stop_rotatable_at}` (component) | `block.rs` | `BaseEntity.flags/OwnerID/skinID`, the 600 s demolish/rotate invokes |
| `Block {grade, skin, model_state}` (component) | `block.rs` | `BuildingBlock` (W4's `ChangeGrade` sets `grade` and swaps the skin colliders) |
| `Decay {building_id, time_placed}` (component; removal leaves the building and re-checks the split) | `block.rs` | `DecayEntity` |
| `BuildingManager` (resource): `max_id`, `buildings: id → decay entities` | `manager.rs` | `ServerBuildingManager` |

`Construction.sockets[i]` is `Links.links[i]`'s socket: compatibility and `CanConnect`
(`stability::socket`), `OBB.Intersects` (`rsf_physics::vanilla::Obb::intersects`), occupancy
(`Links::is_occupied`) and the merge/split traversal share it. Paying (`pay.rs`) and crafting go
through `item::take` (`ItemContainer.Take`/`GetAmount`, `PlayerInventory.Take`/`GetAmount`,
`Item.UseItem`).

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
target, reach (`maxplaceDistance + 1`), `DeployVolume.Check` (overlaps collide with triggers:
the Prevent_Building list is checked before solids, players' colliders last — PhysX's order is
not reproduced: a box's own layer-29 collider and a monument trigger come in either order in the
captures; `LastDeployHit` →
`GetBlockedByErrorFromCollider`: a tagged one toasts `"" "Cannot build this close to {monument}"`
— a detailed error is a plain string, so no token —, an entity's collider "Blocked by {name}"
(`building/blocked_by.rs`: Player {name}, Tree, Ore, Debris, Dropped item, a block's
construction name, else its pickup/repair item's display name: "Blocked by Wood Storage Box"),
the terrain "Blocked by terrain", anything else `error_notenoughspace`), `BuildingProximity.Check` → spawn
(`SpawnConstruction`: grade, health, owner, flags, `AttachToBuilding` + `CheckMerge`, W3's
`server_init` + `UpdateSurroundingEntities`, frame_place / `Deployable.placeEffect`) →
`PayForPlacement` (`Take` per cost with `note.inv itemid -amount`, or `UseItem` of the deployable).
Failures toast `gametip.showtoast_translated 5 token english False` and log at debug under
`rsf_server::validate`. Gathered items now get their held entity (`ItemManager.Create`), so a
picked seed is a planner; `RPC_RequestQualityUpdate` answers with zero qualities. Planners and
deployable items are `ItemModEntity.playerOnlyEntity`: their held entity exists only while a
player holds the item — created on receipt, killed and recreated on a move to another container
or a swap (`entity/held_parent.rs`, OnParentChanged), killed on drop or deposit. Deployed storage
(TC, workbench) gets its inventory at `ServerInit` (`loot::server_init`); the TC opens with
`RPC_OpenLootPanel("toolcupboard")` + `UpdateLoot` and takes MoveItem deposits (`loot/deposit.rs`).

## Boat building blocks

`boat_socket.rs`: the netting socket's mods, the build area volume and the boat-block mods. A station's
netting collider and its build area trigger decide where a block goes; the netting is there only in edit mode
(`deployable/boat_netting.rs`). A block's health is its `ContributingHealth`. placement.json needs
placebake's `PointPositions` and `LimitedEntityTypePrefab`: without the first, every block with a build area
volume is refused. Not ported: finishing a boat, the steering wheel's privilege (who may build), block decay.

## Hammer (W4)

`hammer.rs` (BuildingBlock) and `demolish.rs` (DecayEntity), routed in `rpc_router`. None checks
the held item (vanilla doesn't); all open with `MaxDistance(3)` + `CanInteract`; a short
`DoUpgradeToGrade` read kicks "RPC Error in DoUpgradeToGrade".

| RPC | Port |
|---|---|
| `DoUpgradeToGrade(int grade, ulong skin)` | `GetGrade` (falls back to the default; the grade asset's type/skin decide) → `CanChangeToGrade` (not lower, not the same grade+skin, a real grade; `IsUpgradeBlocked`: `checkVolumeOnUpgrade` → `DeployVolume.Check` at the block's pose, mask `~(1 << layer)`) → `CanAffordUpgrade` (`Decay.CanUpgradeToGrade`, `GetAmount` per `CostToBuild(grade)`; silent refusal) → recently damaged (< 30 s since `SetJustAttacked`: toast `error_upgraderecentlydamaged` with `N0` seconds) → skin not owned (no Steam inventory: any skin ≠ 0 without `alwaysUnlock`) → `PayForUpgrade` (`Take` + `note.inv itemid -amount` as one concatenated string, unquoted) → `DoUpgradeEffect(grade, skin)` to the group → `ChangeGradeAndSkin` (`SetGrade`; on a new grade `SetHealthToMax` and `StartBeingRotatable`; the skin colliders swapped; `SendNetworkUpdate`; `UpdateSurroundingEntities`) → `timePlaced` |
| `DoRotation` | `CanRotate` (`canRotateAfterPlacement`, grades, `Reserved1`; `IsRotationBlocked`: `checkVolumeOnRotate` volumes) → `localRotation *= Euler(rotationAmount)` → `RefreshEntityLinks` + `UpdateSurroundingEntities` → skin colliders rebuilt → `SendNetworkUpdateImmediate` → `RefreshSkin` to the group |
| `DoDemolish` | `CanDemolish`: `IsDemolishSupported` (a block, or `canBeDemolished`), `IsDemolishable` (`server.pve` or `Reserved2`, cleared by `StopBeingDemolishable` after `decayentity.demolish_seconds`) → `Kill(DestroyMode.Gib)`; W3's removal hook re-checks the neighbours (unsupported blocks collapse) |
| `DoImmediateDemolish` | admins (`IsAdmin` flag) only, no window → `Kill(Gib)` |

Both demolish RPCs route for every `DecayEntity` class (`demolish::is_decay_entity`: storage,
deployables, world props from the save), not only placed ones; `MaxDistance(3)` gates the
handler before it runs (as `OnRpcMessage` does, so its probe records only passing calls),
`CanInteract` is checked inside. `DecayEntity.ServerInit`'s `CheckMerge` runs at the end of
`lifecycle::server_init` for every decay entity spawned outside a save load
(`manager::server_init`), whatever spawned it.

Cost: `CostToBuild(from)` = per base cost `Mathf.Ceil(amount × construction.costMultiplier ×
(0.2 when from == the grade's own type, else 1) × Decay.GetCostMultiplier(type))`, the product
evaluated wide (Mono) and narrowed at the call; from `None` it equals the dump's `costToBuild` for
every grade (`tests::hammer_vanilla`). Convars (`ServerConfig::decay`, `building/convars.rs`):
`decay.upgrade_{wood,stone,metal,hqm}_enabled`, `decay.build_twig_cost_multiplier`,
`decay.upgrade_*_cost_multiplier`, `decayentity.demolish_seconds`, `server.pve`.

Repair (`combat/repair.rs`, Hammer.DoAttackShared → BaseCombatEntity.DoRepair): OnStructureRepair,
then 30 s after the last attack ("Recently damaged" toast), cost = BuildCost (a block: its grade's
`CostToBuild(None)` at fraction 1; else `repair.itemTarget`'s blueprint at 0.5) ×
missing-health fraction, `Max(RoundToInt, 1)`, minus `ignoreForRepair`, components stripped to
their first ingredient (`ItemDefinition.Blueprint`: non-craftable ones from blueprints.json
`itemBlueprints`). At most 50 hp per hit, scaled by what the player has; `note.inv` per item
taken; `repair[Full|Failed]Effect` (else the build fx); full health on a DecayEntity resets
`decayTimer`. The cost sum is LINQ's (double) and `health += missing × share` rounds once from
double. Checked against vanilla: vectors `data/vectors/BaseCombatEntity.DoRepair.jsonl`
(`data/scenarios/repair.txt`: boxes, stone foundation, workbenches, auto turret, high wall,
partial and empty inventories, the 30 s boundary; `tests/repair_vanilla.rs`, ignored: needs out/truth),
and `data/repro/repair.txt` (botfarm repro: every repair step equal; only the random impact
variant of `EffectDictionary.LookupEffect` differs, unpinned in a repro).

Building privilege (M4): upgrade and rotation refuse a building-blocked player and
`HasDemolishPrivilege` is `IsBuildingAuthed` (no authorising cupboard → refused); `ChangeGrade`
resets the upkeep timer and dirties the building — see docs/server/PRIVILEGE.md.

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
  only by vanilla re-sending the unchanged belt 0.1 s later (allow-listed). With crafting merged
  the foundation's building plan exists and its DoPlace (life 2, 84.2 s) matches vanilla (spawn
  foundation, frame_place, `note.inv "-151838493" "-50"`, belt update).
- Hammer (W4): `tests::hammer` — twig → wood → stone (`note.inv -151838493 -200`,
  `note.inv -2099697608 -300`, 250 / 500 hp, `DoUpgradeEffect(grade, 0)`, grade in the update,
  the stone skin's collider in place of the twig one), an unaffordable and a same-grade upgrade
  (silently refused, as vanilla), rotation inside the window (wall turned 180°, still linked at
  0.7, `RefreshSkin`) and refused after `StopBeingRotatable`, demolish inside the window (Gib) and
  refused after it, `DoImmediateDemolish` for admins only, and a wall collapsing after its
  foundation is demolished; `tests::hammer_vanilla` — `CostToBuild(None)` equals the dump for
  every grade. `task replay -- --life all`: the corpus `DoUpgradeToGrade` (life 2, 122.2 s)
  matches vanilla (`note.inv -151838493 -200`, `doupgradeeffect`, belt update, update of the
  foundation); vanilla's tree population's `CLIENT_TreeSpawned` in that window is allow-listed.
- Monument no-build volumes (2026-10-29, 26139947): `tests::building_volume` (a tagged
  Prevent_Building box names its monument, an untagged one is Not enough space, outside both the
  workbench deploys). Botfarm `DoPlace`s whose outcome differs from vanilla's: batch-1 43 → 14,
  speed-after2 62 → 2 (vanilla's "Cannot build this close to Harbor/Lighthouse/Substation"; 52 of
  speed-after2's were boxes we placed and vanilla refused). Left: Too close to road vs our Not
  stable enough (road meshes), `error_insideobjects` vs our Line of sight blocked
  (`TestIsBuildingInsideSomething`, ported since), our NoClip AntiHack refusals, and silent `IsActiveItem`
  refusals after earlier inventory divergence.

## Not ported

(Building privilege, cupboards, upkeep, decay: docs/server/PRIVILEGE.md.)
`IsInsideMesh`'s non-legacy walk (`use_legacy_mesh_inside_check` false; ColliderInfo
`AllowBuildInsideMesh`; ported: the legacy ray and `TestIsBuildingInsideSomething`, `building/inside.rs`,
vectors `data/vectors/server/inside-mesh/`), tiered deployable
upgrades (`DoUpgrade`), parenting deployables to their socket entity (`setSocketParent`),
`Socket_Free_Snappable`'s shift snapping, `deployOffset`,
`holdToPlaceDuration`, sleeping-bag limits, boats/deep sea/tutorial/creative branches, bones
(`parentToBone`), ColliderInfo flags / tags / monument membership of solid colliders (DeployVolume
and TerrainCheck treat every solid as untagged and outside monuments; Prevent_Building colliders
carry their monument and `ColliderInfo` flags), `autoFindMonument` tags (oil rigs, underwater labs: untagged here),
`GetBlockedByErrorFromEntity` for NPCs and animals (no display names: Not enough space),
pipe colliders ("Blocked by industrial piping"),
runtime road meshes (not in physics: a box on a road fails its AreaChecks with Not stable enough
where vanilla reaches Too close to road), water beyond the ocean at
rest, conditional models (`modelState` 0), growable genes' plant weights and the quality/growth
model, workbench upgrades and storage, high-wall nearby-block rule. Hammer: ConstructableEntity's
build-progress DoRepair (`combat::repair_construct`) has no PlayerDetectionTrigger block and no
`timePlaced`, its subclasses (ContainerCorpse, RepairableVehiclePad) are skipped, TrainCar's
ActualDeath re-invoke, the teammate `BlockedByPlayer` toast (teams), timed
explosives blocking rotation, custom colours / `RefreshSkin` details, wallpaper, conditional
models, `GlobalNetworkHandler`, navmesh, missions and analytics.
