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

## Order model (what decides a vanilla overlap's order)

- Static pruner (BVHPruner, b2 tree; no-Rigidbody colliders incl. entity statics and the terrain) in
  child1-first DFS, then dynamic AABBPruner: main tree DFS (Pos = greater-centre half first, leaf
  prims in index order), then bucket tree 0, then tree 1. One total order per pruner state.
- Dynamic state depends on: pool order (adds append, removes swap last into the hole), the
  rebuild phase (~rate−3 build calls + 4 steps per cycle; work units adapt), objects added since the
  last `prepareBuild` snapshot (bucket, timestamp-flipped trees), dirty-list order of moves.
  So it is global: every dynamic shape on the server, from boot.
- Ours today: terrain, map statics (our BVH), entity colliders (`DynamicSet::resolve` = slot index
  order), triggers; `weapons/explosive/radius.rs::vis_entities` sorts by net id.

## Crude (open)

- Car 3572, engine 4009, tank 4015 all sit on the car's Rigidbody → dynamic pruner. Spawn frame 32,
  modules frame 40 (engine first), blast frame 64: most likely all in the bucket's incremental trees;
  which tree index each lands in depends on the global rebuild phase.
- A vector world is built from the packet (`vector/park.rs` → `add_colliders`), so vanilla's pruner
  state (population, phase) isn't in it. Decision: the 4 known lines stay known, for this reason; no
  acceptance. Later option (not built): pin a captured dynamic-pruner layout (extend tools/truth
  `PxPruner.cs` to the AABBPruner: vtable GOT 0x222e228; field offsets from rsf-physx's SqAABBPruner.h).
- Missing inputs for a live-server port: per-prefab Rigidbody presence (truth has none: components.json
  has no Rigidbody; entities.json has only serialized `rigidBody` fields, ~10 set; ours has only the
  `ROOT_BODY`/`MOVED_BODY` lists in entity/colliders.rs; add it to tools/truth/src/ComponentDump.cs `Wanted`
  with `$path`), Unity's shape creation order on instantiate,
  reparent = remove from static + add to dynamic, simulated-body bound sync (no solver port).

## worlditem-spoil (open)

- Vanilla `AntiHack.TestNoClipping` (AntiHack.cs:233-278) returns the same bool for any overlap order
  (blocking = any collider; recheck flags; closest-hit casts). Ours (rsf-antihack noclip.rs:96-159) is
  the same shape. Not an order effect.
- Traced (master 23385e88, leased copy out/physorder/spoil-master): 1156 of player 22763's 1160
  `tick rejected (too_far true)` lines are forced to one point, (701.418, 4.237, -677.958), all after
  the first `AntiHack NoClip … (13, 32178) magnetcrane.entity.prefab … cast 0` (log t 30.434). The crane's
  Vehicle_Detailed (13) collider sets `recheck`; our ray/sphere recheck then hits the crane, vanilla's
  doesn't. The path end stays at the NoClip point and the recorded ticks never come back to it, so every
  tick after that is rejected → the ForcePositionToParentOffset flood. Only 4 rejections are elsewhere.
- Next: which crane collider the recheck hits and its pose vs vanilla (crane arm/magnet transforms,
  Vehicle_Detailed shapes from the prefab); a `repro` probe of vanilla's cast at that path.

## Native b2 (static) functions, for the entity-static insert port

- insert 0x1f90ae0 (255 B, slot 0), first commit 0x1f90df0 (234 B), b2InsertLeaf 0x1f94630 (872 B),
  b2FindBestSibling 0x1f934a0 (1337 B), b2RotateNodes 0x1f939e0 (3142 B), remove 0x1f94c30 (71 B).
  Port from box2d v3 `b2_dynamic_tree.c` logic, verify with physx_oracle.c calling these on a fake pruner.
- Helpers: `<scratchpad>/physorder/vt.py <relocs.txt> <vtable>` prints vtable slots; relocs from
  `readelf -r -W UnityPlayer.so | awk '$3=="R_X86_64_RELATIVE"{print $1,$4}'`; FDE ranges from
  `readelf --debug-dump=frames`. Disassembly dumps: `<scratchpad>/physorder/{ov,aov}.s` (not tracked).

## Open / next

- Wire: entity colliders on a Rigidbody (library `on_body`/`moved_body`) into an AabbPruner (adds, moves as
  `mark_dirty` — ours remove+re-add today: `entity/colliders.rs::move_colliders`), `after_sync` per fixed step
  (clocks/fixed.rs), `flush_updates` before each query; overlap results ordered static pruner → dynamic.
- Entity statics (no Rigidbody) go in Unity's BVHPruner at once (b2InsertLeaf 0x1f94630, rotate 0x1f939e0,
  remove 0x1f94c30): not ported.

## Files read

- out/physx/src/physx/source/scenequery/src/SqAABBPruner.cpp:93-848 (add/update/remove/overlap/commit/buildStep)
- SqIncrementalAABBTree.cpp:96-800, SqIncrementalAABBPrunerCore.cpp:49-277, SqExtendedBucketPruner.cpp:225-520,710-776
- SqAABBTree.cpp:59-314 (FIFO, flatten, progressiveBuild), SqAABBTreeUpdateMap.cpp:40-197, SqPruningPool.cpp
- geomutils/src/GuAABBTreeBuild.cpp (split = node-box centre, Pos = greater first), GuAABBTreeQuery.h:59-120
- SqSceneQueryManager.cpp:110-180 (dirty list), 286-500 (add/remove/afterSync/flushUpdates)
