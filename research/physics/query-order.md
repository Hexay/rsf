# Physics query order (fix-physorder handover)

Goal: our overlap/ray results in vanilla PhysX order. Causes: crude Vis.Entities order
(data/vectors/server/hurt-crude/known.txt), worlditem-spoil NoClip oversend (research/recapture-handover.md § Open).
Static pruner background: research/physx-pruner.md, docs/physics/PHYSICS.md § Pruner order.

## Native facts (UnityPlayer.so 26139947)

- `PrunerExt::init` 0x1f72540: case 1 allocates `Sq::AABBPruner` (0x220 bytes, ctor 0x1f74490, `esi=1` =
  incremental); case 3 `Sq::BVHPruner`. Class names from `ReflectionAllocator<…>::getName` strings
  (0x281a42 AABBPruner, 0x1a18f9 BVHPruner, 0x2562dd BucketPruner).
- Pruner vtable layout (both): slot 0 addObjects, 6 raycast, 7 overlap, 8 sweep. AABBPruner vtable 0x221f018
  (GOT 0x222e228); BVHPruner 0x221f3e0 (GOT 0x222e270).
- AABBPruner::overlap 0x1f74db0: main tree, then `mBucketPruner.overlap` 0x1f7ad20 iff `mIncrementalRebuild`
  (+0x1f0) and core tree counts (+0xec, +0xa4) + merged-map size (+0x144) ≠ 0: exactly 4.1.2 source
  (SqAABBPruner.cpp:264-322, ExtendedBucketPruner with IncrementalAABBPrunerCore, USE_INCREMENTAL_PRUNER 1).
  Source paths in .rodata: `PhysX-Custom/physx/source/scenequery/src/Sq{AABBPruner,AABBTree,ExtendedBucketPruner,
  IncrementalAABBPrunerCore,…}.cpp`.
- BVHPruner::overlap 0x1f90f10 (switch on geometry at 0x1f90f58): stack DFS; while the node passes, a leaf
  (byte +0x26 bit 2) reports its payload (`payloads + 16·handleToIndex[child1]`) and breaks, else child2
  (+0x1c) is pushed and child1 (+0x18) taken. So child1 first, as the sweep/raycast.
- Scene query order (NpSceneQueries.cpp:766-806): static pruner, then dynamic, then compound; Unity reports
  touches in that order; Vis.Entities keeps first-seen entity order (Vis.cs:64-90), RadiusDamage doesn't sort.
- Rebuild rate: scene passes 100 → `setRebuildRateHint` keeps 97 (SqAABBPruner.cpp:374).

## Done (push 1, pure)

- `crates/rsf-physics/src/pruner_aabb/`: PhysX 4.1.2 AABBPruner(incremental) — PruningPool (stale slots past
  the count kept), AABBTree progressive build (FIFO, Pos first), update map, IncrementalAABBTree (+rotation),
  IncrementalAABBPrunerCore, the build-step state machine, PrunerExt dirty list. `visit` = overlap order.
  Main-tree node boxes/refit not kept (topology only; TODO(exact) for ray/sweep order over dynamics).
- Oracle `crates/rsf-physx` bin `pruner-order-check` (cpp/pruner_oracle.cpp drives the real Sq::AABBPruner):
  65 seeds (10–20k live objects, clustered, adds/moves/removes/steps) — full order equal on every query, and
  every sphere overlap is a subsequence of the full order (overlap order = one total order per state).
  Scratch runners: `<scratchpad>/physorder/{sweep,oracle,ut}.sh`.

## Open / next

- Wire: entity colliders on a Rigidbody (library `on_body`/`moved_body`) into an AabbPruner (adds, moves as
  `mark_dirty` — ours remove+re-add today: `entity/colliders.rs::move_colliders`), `after_sync` per fixed step
  (clocks/fixed.rs), `flush_updates` before each query; overlap results ordered static pruner → dynamic.
- Entity statics (no Rigidbody) go in Unity's BVHPruner at once (b2InsertLeaf 0x1f94630, rotate 0x1f939e0,
  remove 0x1f94c30): not ported.
- Crude vectors: a vector world is built from the packet, so vanilla's pruner state (global dynamic population,
  rebuild phase) is not in it.

## Files read

- out/physx/src/physx/source/scenequery/src/SqAABBPruner.cpp:93-848 (add/update/remove/overlap/commit/buildStep)
- SqIncrementalAABBTree.cpp:96-800, SqIncrementalAABBPrunerCore.cpp:49-277, SqExtendedBucketPruner.cpp:225-520,710-776
- SqAABBTree.cpp:59-314 (FIFO, flatten, progressiveBuild), SqAABBTreeUpdateMap.cpp:40-197, SqPruningPool.cpp
- geomutils/src/GuAABBTreeBuild.cpp (split = node-box centre, Pos = greater first), GuAABBTreeQuery.h:59-120
- SqSceneQueryManager.cpp:110-180 (dirty list), 286-500 (add/remove/afterSync/flushUpdates)
