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
