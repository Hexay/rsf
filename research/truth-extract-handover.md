# truth-extract handover

Task: truth the port queue was blocked on (research/queue-handover.md § blocked, fix-queue).

## Added (tools/truth, docs/truth/TRUTH-EXTRACTOR.md § Files)
- `prefabcomps.json` (PrefabCompDump.PrefabComps): BaseEntity.Components + IOnParentSpawning per entity
  prefab → `truth::prefab_comps::PrefabCompTable` (`on_parent_spawning()` = active only).
- `prefabattributes.json` (PrefabCompDump.PrefabAttributes): PrefabAttribute.server library →
  `truth::prefab_attributes::PrefabAttributes::find(id, indexed_type)` / `find_first`.
- `validbounds.<size>.<seed>.json`, `monumenttags.<size>.<seed>.json` (WorldBoundsDump) →
  `truth::world_bounds::{ValidBoundsData, MonumentTags}`.
- Readers are unwired (fix-queue ports the methods and wires them).

## Results
- 1000/12345: worldBounds center 0, extents 4000 (shared.prefab, a scene constant); TutorialBoundsSize 400.
  8 monuments, 66 tags: 41 attached (= closest), 24 autoFind unresolved at boot (closest given), 1 attached ≠ closest.
- 2000/2026: validbounds byte-identical to 1000/12345 (kept per-world named anyway); 41 monuments, 350 tags:
  290 attached = closest, 32 attached ≠ closest, 28 autoFind unresolved.
- Observation: installed out/truth/26139947/monuments.json (38) = 1000/12345's 8 + 2000/2026's 30 whose root
  isn't among those 8 (a merge by root). world::monuments keys by root (fine); events/heli/data.rs reads it as
  one world's list order (wrong for either world). monumenttags.<size>.<seed>.json has each world's true list.
- prefabcomps: 2412 prefabs; 557/557 components.json `$componentIndex` agree with `entityComponents`.
- prefabattributes: 1876 prefabIDs, 49 indexed types (TerrainAnchor, SocketMod, TerrainFilter … largest).

## Staged truth
- out/truth-stage/truth-extract/1000.12345/{prefabcomps,prefabattributes}.json, validbounds/monumenttags.1000.12345.json
- out/truth-stage/truth-extract/2000.2026/{validbounds,monumenttags}.2000.2026.json
- Install after the pin lands: all new files (no existing file changes, no consumer reads them yet).

## Files read (path:range → fact)
- decomp BaseEntity.cs:1440 Components = GetComponentsInChildren<EntityComponentBase>(true), cached.
- OnParentSpawningEx.cs:7 BroadcastOnParentSpawning = GetComponentsInChildren<IOnParentSpawning>() (active only);
  called from BaseEntity.Spawn (BaseEntity.cs:3179). Implementors: BaseEntity, HittableByTrains.
- PrefabAttribute.cs:55-120 Library.Find: per prefabID AttributeCollection keyed by GetIndexedType, Add order.
- ValidBounds.cs: worldBounds serialized only (no writers); IsInsideOuterBounds grows x/z by TutorialBoundsSize·2.
- PreventBuildingMonumentTag.cs:77 GetAttachedMonument caches FindClosest; TerrainPath.cs:75 FindClosest:
  Distance2D(transform.position), strict `<` (first wins ties), skips Unity-null.
- PoolableEx.AwakeFromInstantiate activates an instance's root only (children keep template activeSelf).

## Per-world truth (fix-cargoworld, fix-worldtruth)
Loaders read `<stem>.<size>.<seed>.json` through `truth::per_world::require` (panics when the dump covers the
world, i.e. its monuments file exists, but lacks the stem). Stage: out/truth-stage/truth-extract/world/stage
(installed file byte-copied for its own world, fresh dump for the other); noise-ref/ = fresh same-world dumps.

| file | installed was | effect before | full A/B (base 0fe9a2589, 263 entries) |
|---|---|---|---|
| cargo | 1000.12345 | 2000.2026 used 1000.12345's patrol path | landed 0fe9a2589: 0 changed |
| mapentities | 1000.12345, guarded | 2000.2026 save loads spawned none | 262 changed: +32 kept map entities (28 sirenlightorange, 2 alarmsound, 2 oil_rig_radiation) |
| mapspawn, powerlinespawns | 1000.12345, guarded | 2000.2026 fresh worlds got none | 0: no entry boots fresh |
| radiation | 2000.2026 | 1000.12345 got 2000.2026's monument zones | 0: events28-keycard (only 1000.12345 entry) byte-identical |
| doornav, indnav, modvol | 1000.12345, unguarded | wrong world's gates/area 62/indnavs | 0: navbuild has no coverage hits |

- Vanilla for the mapentities move: SaveRestore.cs:83 ClearMapEntities keeps `DisableSave && !enableSaving`
  entities; SaveRestore.cs:238-244 `SpawnAsMapEntity`s them after the records' InitLoad, before the records spawn.
- The 262 moves: uids +32 (idmap, end saves, wire ids at equal lengths), entity indices in logs; randlog, aitrace,
  coverage identical; statediff A/B equal everywhere. Two same-frame send swaps (ECS/pruner order exposed):
  - occlseen-hunt-s2: `watch_holdables` (entity/holster.rs:188) schedules UpdatedVisibleHolsteredItems in query
    order; vanilla Invokes it inside the RPC (PlayerInventory.cs:364-377), i.e. RPC arrival order. B's destroy
    order matches vanilla (A by luck); the snapshot order still differs from vanilla in both. Fix: schedule at
    the add/remove call site.
  - combat3-groundwatch-s40: stability/queue.rs notify_neighbours walks vis::entities = physics overlap order;
    B's 32 extra colliders change it. Vanilla destroys drumkit then autoturret (A's order); the overlap-order port
    is the pruner work.
- Per-boot variance (same world, two vanilla boots; noise-ref vs installed): doornav gate doors' Open flag (8)
  and quaternion sign; mapspawn health (mission NPCs), net ids; modvol random-spawn crates/containers
  (1669 shared, 11 vs 45 unique); indnav entity ids + one moved navmesh; radiation scene order. Don't judge a
  re-dump by bytes.

## Dropped items: physx mode vs the default sphere (parked)
At master b49a77127, A = default, B = physx build with `+rsf.physx 1`; generic_world EntityPosition vs vanilla
(scratchpad posdist.py: median / p90):

| entry | default | physx |
|---|---|---|
| itemphys-poses-s10 | 0.000 / 0.025 m | 0.094 / 0.99 m |
| itemphys-poses-s40 | 0.000 / 0.026 m | 0.090 / 2.47 m |
| loot-countdown | 2.78 / 2.78 m | 2.92 / 2.92 m |
| gather-herdjoin-r2 | 0.73 / 0.92 m | 0.77 / 1.00 m |
| items-woundsave-s32 | no paired sends | no paired sends |

- Physx FAILs regress on all 5 (state≠ about 2×, s10 483 vs 203). Much of it is modular cars that never sleep
  (EntityPosition ours 94–96, vanilla 0; passed to fix-car-sim). Physx end poses are within ~1 cm and 1°; default
  mode's are exact on s10 with no pins (at_rest/bodies empty).
- Decision (main): physx stays the long-term exact path; item trajectory work there waits until cars sleep.

## Overlap order (fix-overlaporder)

- Ported: one BVHPruner::overlap walk for `vis::entities` and `overlap_owners_ordered`; table and caveats in
  research/physics/query-order.md (inversions vs vanilla 1134 → 1114, 2 entries away).
- The 2 away are not the appended-statics TODO(exact) (overlap.rs): their swapped sends are entities only.
  sja2-flamepin-s10: four fresh fireball children, vanilla 13,11,14,12 vs ours 13,12,14,11, so new proxies
  land elsewhere in our tree than PhysX's (pruner/entities.rs TODO(exact): bounds / insertion). vehicles-ramupdate:
  two entity destroys swap. Not traced further (main: stop).
- combat3-groundwatch-s40's drumkit/autoturret GroundWatch order is unchanged by the port. Suspect: when pending
  static moves flush relative to the 32 kept map entities (`DynamicSet::flush_static_moves`). Main: don't hunt it
  on the wall-clock capture; check it when a det scenario shows it.

## Boot child send order rides bevy table order (for fix-snapqueue)
- clocks3-loot-w8: vanilla sends catapult.ammo_storage (34856) before catapultseat (34858) in all 9 frames
  both go out. Ours' order is their group join order (`entity::groups::enter_visibility`, TODO(exact)), and
  boot-spawned children join in table-iteration order. Moving the restored decor scale's `EntityScale` insert
  ahead of `init_restored` flipped the pair; fix-treescale now inserts it at restore spawn (no archetype move).
- So master matches vanilla here by luck. Settle the vanilla key on a det scenario; don't hunt on wall-clock captures.

## Open, handed to fix-det
- Boot sites after the randall re-record (RSF_TAP_RAND_SITES=*): check ours' grouping per site against the new
  records, in det-ai-short divergence order: BasePlayer.StartHealth, NPCPlayer.EquipLoadout (vanilla 123 records
  vs ours' 12 sim calls), EventSchedule.OnEnable, WaterCatcher.ServerInit, DeepSeaManager.ResetTimeToNextOpening.
  One commit each with a boot.json showing the site pinned; a non-grouping case goes to main with its owner.
- Done here: TreeEntity (fix-treescale), GrowableEntity (fix-growseed: no boot farm draw).
- Truth gaps det's corpus needs: never collected from fix-det; dump with tools/truth (TruthMod `o.Run`), stage
  under out/truth-stage/, main installs.
- The two Overlap order suspects above (combat3 flush timing, flamepin proxy insertion) on a det scenario.
