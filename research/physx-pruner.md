# PhysX scene-query order in Unity (build 26139947)

Why: a sphere sweep hands each shape the distance an earlier blocking hit shrank, and the
heightfield's answer depends on it (docs/physics/PHYSICS.md § Native oracle, shrunk distance).
Ours visits the terrain first; 5 out/events14/hf probes need it after layer-16 statics, the heli
main check (h2, dump 37) needs it first. Findings from UnityPlayer.so (fix-events16, 2026-11-13).

## Structures

- `PrunerExt::init` (0x1f72540) switches on four types: 0 BucketPruner, 1 AABBPruner
  (incremental), 2 AABBPruner (static), 3 **BVHPruner**. Type 3 is Unity's PhysX-Custom addition;
  PhysX 4.1.2 source has only 0–2 (`SqSceneQueryManager.cpp:83-85`).
- Unity's create-scene (0x15b5fb0) starts from rodata 0x15be20 (static 1, dynamic 1, rebuild rate
  100, update mode 0) and overrides `staticStructure`: Automatic → 3 when `settings+0x5c` is set,
  else 2. Rust's globalgamemanagers PhysicsManager: `m_StaticStructureType 0`,
  `m_IncrementalStaticBroadphase 1`. So **statics: BVHPruner; dynamics: AABBPruner (incremental,
  rate 100)**. Inferred link: `settings+0x5c` = `m_IncrementalStaticBroadphase` (by position);
  confirm with a live read: NpScene+0x21d0 = `PrunerExt[0]`, type at +0x28 (expect 3).

## Query order

- Static pruner fully before dynamic (`NpSceneQueries.cpp:816-821`), one shrinking distance.
- BVHPruner::sweep (0x1f91e00): stack DFS; when both children are hit the one whose centre is
  nearer along the direction goes first (0x1f922b0: `dot(c2 − c1, dir) > 0` → child1 first), the
  other is pushed; popped nodes are re-tested against the shrunk distance; one object per leaf.
  Same rule as `GuAABBTreeQuery.h:196-211` for the dynamic tree (main tree, then bucket:
  `SqAABBPruner.cpp:324-341`).

## Tree

- No rebuild: the first commit (0x1f90df0) inserts the pool in pool order, later adds insert at
  once (0x1f90ae0), removal 0x1f94c30. Insert = box2d v3 `b2InsertLeaf` (0x1f94630: new parent's
  child1 = sibling, child2 = leaf, refit and `b2RotateNodes` 0x1f939e0 up to the root); sibling
  choice = `b2FindBestSibling` (0x1f934a0) on 3D surface area `2(xy+yz+zx)`, centre-distance
  tie-break. Node 40 bytes: AABB, child1/handle +0x18, child2 +0x1c, parent +0x20, height u16
  +0x24, flags +0x26 (bit 4 leaf).
- The shape depends on Unity's add/remove history. A model built from the vanilla scene dump
  (out/events14/scene-m2sav.txt, 1.01-inflated bounds, six insertion orders) puts the terrain 4–6
  levels deep; its sibling holds most map statics (centre y ≈ 0 vs the terrain's −224.5), so a
  downward sweep visits them first: all 5 probes in 5 of 6 orders. Near-horizontal casts depend
  on the sibling's centre, which moves with the order (Δx 106–372 m): no global rule.

## Port plan

1. rsf-physics: the b2 tree (insert/remove/rotate/find-sibling, f32) and its sweep/ray traversal.
2. `World::cast` (world/query.rs) walks one static tree (terrain, map statics, Rigidbody-less entity
   colliders) calling the narrow phase / heightfield per leaf in visit order, then the dynamic
   AABB tree for Rigidbody colliders.
3. Data: a truth-mod dump of the live BVHPruner (`PrunerExt[0].pruner`: nodes at +0x38, root at
   +0x40; leaf handles → payloads via +0x20/+0x18; payloads → Colliders as `PxShapes.cs` does),
   baked per world as the base topology; entities insert with the ported insert in spawn order.
4. Interim: the terrain as one leaf whose turn among the statics follows its dumped ancestors'
   sibling centres.
