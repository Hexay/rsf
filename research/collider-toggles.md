# Runtime collider toggles (build 26139947)

Vanilla `SetActive` / `.enabled =` on a field whose GameObject holds colliders, inside a
BaseEntity subclass's InitShared, ServerInit, PostServerLoad, Load, FixedUpdate, Update,
OnFlagsChanged, LateUpdate, Spawn, DoServerDestroy (and same-class methods they call, one level).
Ours bakes every prefab collider as active unless something here removes it. How ours applies one:
docs/physics/SEMANTICS.md § Runtime collider toggles.

Regenerate: `python3 -I tools/coltoggle.py [BUILD] [PPTH]` (joins out/decomp, truth entities.json /
fieldposes.json and the library's part paths).
"Parts" = library parts under the field's GameObjects over all the type's prefabs. "2000 map" =
the type appears in a det-* regress entry's vanilla spawns.

| Type | Method | Field | Condition | Parts | 2000 map | Ours |
|---|---|---|---|---|---|---|
| HotAirBalloon | FixedUpdate | balloonColliders | `!IsSleeping() \|\| inflationLevel > 0` | 2 | yes | fix-balloonenv |
| VineSwingingTree | InitShared | StumpCollider | `enabled = false` | 3 | yes | fix-scarecrowgap (library removal) |
| VineSwingingTree | InitShared | BranchRoots | `SetActive(true)` (active in prefab) | 7 | yes | no-op |
| Elevator, ElevatorStatic | Load / OnFlagsChanged | FloorBlockerVolume | `Floor > 0`, then Reserved1 | 4 | yes | fix-balloonenv |
| ElevatorLift(Player) | OnFlagsChanged > ToggleMovementCollider | MovementCollider | `!Busy` | 1 | yes | fix-balloonenv (rsf-vehicle helper was never applied) |
| StagedResourceEntity | Load > UpdateStage | ResourceMeshColliders | per stage | 59 | yes | ported (`ColliderStage`) |
| ReactiveTarget | OnFlagsChanged > SetColliders* | movablePlayerForceTrigger | knocked down | 1 | yes | ported (`target_colliders`) |
| ApartmentRoom | Load > SetStaticFurnitureVisible | FurnitureObjects | furniture state | 306 | no | not ported |
| ConstructableEntity | ServerInit > SetState | states | `i <= index` | 61 | no | not ported |
| CargoShipContainer | ServerInit, Load > UpdateDressingVariant | DressingVariants | `dressingVariant == i` | 24 | no | not ported |
| BatteringRam | PostServerLoad > DisableDoor | doorTransform | false | 2 | no | not ported |
| BoatBuildingStation | ServerInit | Netting | false | 2 | no | not ported |
| DiverPropulsionVehicle | ServerInit, OnFlagsChanged | characterWorldCollider | Busy | 2 | no | computed (`dpv_on_flags_changed`), never applied |
| GraveyardFence | ServerInit > UpdatePillars | pillars | overlap of another fence | 2 | no | ported (`fence_port`) |
| RepairableVehiclePad | ServerInit, OnFlagsChanged > UpdateRepairedVisuals | damagedVisuals | `!isRepaired` | 2 | no | not ported |
| PlayerHelicopter | ServerInit | preventBuildingObject | true (inactive in mini/scrap prefabs) | 1 | no | not ported |
| Sail | Load, OnFlagsChanged > ToggleColliders | Raised/LoweredCollider | `Lowered` | 1+1 | no | not ported |
| SingleUseMissionStorageContainer | ServerInit > StartPlayerRepulseCountdown | mainCollider | false | 1 | no | not ported |

Not covered by the sweep: toggles through `GetComponent<Collider>()` or child lookups rather than a
field, nested classes, calls more than one level deep, and non-entity MonoBehaviours
(`EntityFlag_Toggle` is ported for the elevator only).
