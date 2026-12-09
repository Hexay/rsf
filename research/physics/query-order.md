# Physics query order (fix-physorder handover)

Goal: our overlap/ray results in vanilla PhysX order. Causes: crude Vis.Entities order
(data/vectors/server/hurt-crude/known.txt), worlditem-spoil NoClip oversend (research/recapture-handover.md § Open).
Static pruner background: research/physx-pruner.md, docs/physics/NATIVE-ORACLE.md § Pruner order.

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
- Vanilla probe (fix-recapture, data/repro/crane-noclip.txt, out/recapture/crane/vanilla-server.log): ours'
  first 4 NoClip paths in a fresh crane's frame → ret False, no overlap/ray/sphere hit.
- Ours' library pose differs (crane-local centres, `rsf-physics list --detail` composed vs vanilla bounds;
  `<scratchpad>/physorder/cranecmp.py`): magnet L13/L15 mesh ours (0, 2.92, 6.22) vs vanilla (0, 3.57, 10.10);
  Arm02 box ours (0, 7.60, 6.59) vs vanilla (0, 7.36, 7.46). Ours = the un-animated prefab transforms; vanilla's
  arm nodes sit where the Animator puts them (Arm_01/Arm_02/yaw states). Path: local (0.65, 0.48, 7.78).
- Recorded state is all-default (extension 0, raise 0, yaw 0, no driver; capture 4b, out/recapture/crane2).
  Proof (`<scratchpad>/physorder/chaincmp.py`, ours' magnet part chain vs vanilla `rsf.dumpnodes`): every
  node's local TRS equal except Arm02 lrot (ours 0,0,0.9427,0.3336 = prefab rest; vanilla 0,0,0.8331,0.5532)
  and Magnet lpos (ours 0; vanilla -0.9602,0,0). So ours = unanimated prefab, vanilla = Animator-evaluated.
- Truth `craneposes.json` (tools/truth/src/CranePoseDump.cs; staged out/truth-stage/physorder/craneposes.json, not
  installed): `trajectory` = a fresh crane's vanilla ticks (VehicleFixedUpdate, then the Fixed-mode Animator step;
  fixedDeltaTime 0.0625: Bootstrap.cs:90, `time.sv_steps` unset in s6), per collider its chain at step 0 and at each
  change, per step the synced state. Default state: yaw 1 → 0 at step 1 (`yawState %= 1f`); every arm collider
  changes once, at step 1, then constant to 128; step 1's Arm02 lrot = vanilla dumpnodes bit for bit
  (0x3f554442, 0x3f0d9c1f). Exception: Arm02/CylinderTop02 (L13) cycles with period 8 from step 1.
  `states` (grid, 600 steps each, `lastChange`/`changes`): no transitions; non-default states keep moving → those
  stay TODO(exact) (clip port). Window: crane 32178 spawns frame 7434 (t≈29.837), first NoClip t 30.434: N≈9-10.
- Hit part (spoil-diag, 7eb23e6c4's NoClip log, `out/physorder/spoil-diag/`): the first crane NoClip (t 30.434)
  hits Magnet_Collider_DETAIL (L13) at rest. AABB centre crane-local (0, 2.52, 6.59); rest chain origin (0, 2.92,
  6.22); vanilla step 1 (0, 3.57, 10.10). Not CylinderTop02, so the period-8 phase plays no part; the `.crn`
  step-1 magnet pose should clear that hit (crane-ab confirms).
- Done (push 3, see § Relaunch state): bake sidecar from `trajectory` as `library/door_poses.rs` (per-step chain; step ≥ 1 constant
  but CylinderTop02's phase) → rsf-server poses the crane's parts by fixed steps since spawn while its synced
  state stays default; else the step-1 pose + TODO(exact). Confirm the hit part from 7eb23e6c4's NoClip log
  (`part` AABB) first. Staged rebake + all-entries A/B before install.

- After the `.crn` (crane-ab B run = 685aa29b1 + the now-installed library, `out/physorder/crane-ab/worlditem-spoil/b`):
  "10 vs 24" compared different things (our `too_far` log lines vs a vanilla RPC total). Per connection,
  report.txt `ForcePosition` lines: conn 1 12/12, conn 2 (player 22763) 14/14, conn 3 16/15, every
  time within 0.01 s. Player 22763 has nothing missing. The 10 `too_far` lines are part of those
  matched ForcePositions.
  - The 1 missing (conn 3, vanilla 36.63): action #101 `rpc_wantsdismount` on vanilla 32474
    `player_temp_ragdoll` ("none in ours"): `BasePlayer.Ragdoll`/`CreateRagdoll` (BasePlayer.cs:9997-10030) mounts
    the player on a temp ragdoll, and the dismount sends `forcepositionto`. Unported (no `BaseRagdoll` port;
    `dismount.rs:62` says so). The same happens in A. Unowned: needs a temp-ragdoll port.
  - The worse snapcount pair: conn 2 (…711895), vanilla 26288 = Stag (spawned frame 0, `det-spawns.jsonl`):
    unordered 2 / base 3 / head 4. Head's extra is at 39.956, when conn 2 enters new groups. That burst is
    87 ours vs 86 vanilla entities, equal except the stag (`snapcount --t 39.9 40.0`). Vanilla sends the stag
    once, ordered. Ours sends it ordered and again in the group-entry burst (unordered). A didn't burst (the
    player was stuck), so the pair only shows now that the player moves as vanilla's does. Not decided: vanilla
    leaving out an entity it already networks to that connection, or vanilla's stag sitting in a group the
    player already had. Either way it's group-entry snapshot selection. Owner: fix-snaporder-frames (snapshot
    queues, 4cc8ccc62). Not physics.

## Static b2 tree (push 3, pure): `crates/rsf-physics/src/pruner_b2/`

- Ported: tree init 0x1f93280, AllocateNode 0x1f93360 (grows by half), CreateProxy 0x1f94ba0, DestroyProxy
  0x1f94c30, MoveProxy 0x1f94c80 (remove + insert, no rotation), b2InsertLeaf 0x1f94630, b2FindBestSibling
  0x1f934a0, b2RotateNodes 0x1f939e0, b2RemoveLeaf 0x1f949a0. Reference: box2d v3.0.0 `src/dynamic_tree.c`
  (downloaded to out/physorder/b2/ref/, not tracked). Native vs box2d: surface area `2((dx·dy+dx·dz)+dy·dz)`,
  leaf = flags bit 4 (not height 0), rotate ORs the enlarged bit (2) in, RemoveLeaf's refit stops at the first
  ancestor whose recomputed box (f32 ==) and height are unchanged, FreeNode keeps the height. Unions are
  `minss/maxss(first, second)` with the operand order kept.
- Tree struct (pruner + 0x38): nodes +0, root +8, nodeCount +0xc, capacity +0x10, proxyCount +0x14, freeList
  +0x18, stat counters +0x60..+0x88. Default node: c1 = c2 = parent = −1, height 0, flags 1; a leaf: c1 = user
  data (the PrunerHandle), c2 = 0, flags 5.
- BVHPruner slots: 0 addObjects 0x1f90ae0 (pool add 0x1f78820, then CreateProxy per added handle iff built
  `+0xe8`), 1 removeObjects 0x1f90be0 (DestroyProxy iff built, pool remove 0x1f78960; pool empty → tree
  released, built = 0), 2 updateObjectsAfterManualBoundsUpdates 0x1f90ca0 (MoveProxy with pool bounds),
  3 updateObjectsAndInflateBounds 0x1f90d10 (pool bounds = new ± (max − min)·0.005, then MoveProxy), 4 commit
  0x1f90df0 (not built and pool non-empty: init with `n + n/4 + 64`, CreateProxy in pool order, built = 1).
  handle → proxy map at +0xc8 (size +0xd0).
- Oracle: `rsf-physics b2-check --oracle out/unity-native/physx_oracle` (`oracle_b2.c` `b*` lines: one native
  tree; allocations through a fake PxFoundation installed at the variable GOT 0x222d998 points to). Four box
  modes by seed (integer grid with ties, repeated/flat boxes, world-scale ±4000, clustered); 50 % create, 20 %
  destroy, 30 % move (a fifth to the same box); init capacity 1–80, so the pool grows. 40 seeds × 3,000 ops
  hashed after every op, and 200 seeds × 10,000 ops (`--every 64 --seed 1000`): every proxy and every hash
  equal. Not wired yet (§ Open / next).
- Helpers: `<scratchpad>/physorder/vt.py <relocs.txt> <vtable>` prints vtable slots; relocs from
  `readelf -r -W UnityPlayer.so | awk '$3=="R_X86_64_RELATIVE"{print $1,$4}'`; FDE ranges from
  `readelf --debug-dump=frames`. Disassembly dumps: `<scratchpad>/physorder/{ov,aov}.s` (not tracked).

## Relaunch state (2026-11-24, round 2)

- Jobs chain on log files (each waits for the previous `^done`); scratchpad runners `<scratchpad>/physorder/`:
  1. `truth-ab.sh` → `out/physorder/truth-ab.log`, `truth-ab/{control,ab}.txt` (A = 5d292d386 + installed truth,
     B = 77c0bd69d + staged via `RSF_REGRESS_TRUTH`; nothing reads the field: expect same but coverage).
  2. `logab.sh` → `log-ab.log`, `log-ab/{control,ab}.txt` (7eb23e6c4 vs 77c0bd69d, its parent's binary), then
     `spoil.sh diag` → `out/physorder/spoil-diag/` (NoClip lines carry `part <AABB> at <owner Transform>`).
  3. `crane-ab.sh 685aa29b1 10c227d26` → `crane-ab.log`, `crane-ab/{control,ab,changed}.txt`, per changed entry
     `crane-ab/<e>/{a,b}` + snapcount L1 + too_far count (A = the master merge 10c227d26 + live library; B =
     685aa29b1 + staged library via `RSF_REGRESS_COLLIDERS`). Vanilla worlditem-spoil: 24 forced positions.
- Push 3 (5bfca7218 + spawn-frame fix 685aa29b1, on master merge 10c227d26): `.crn` sidecar (`library/crane_poses.rs`) + `vehicle/crane_colliders.rs`;
  `Vehicle::animator_steps` counts fixed steps (`engine::fixed_step` end). Staged bake
  `out/physics-stage/physorder/26139947/` (`cranebake.sh`): every other file byte-equal to live, `.bv4` reflinked;
  crane 38 paired / 1 unpaired (fuel_storage, constant), 15 posed, steps 128, period 8 (proved over the 600-step
  default run). `crn.py <.crn>` summarises it. Unit tests `crane_poses::` 2 pass.
- Step count (why derived, not estimated). Vanilla ticks a crane once per fixed step from ServerInit on:
  BaseMountable.cs:863-865 `if (isMobile && …) { AllMountables.Add(this); }` (ServerInit), ServerMgr.cs:1666
  `BaseMountable.FixedUpdateCycle();` (ServerMgr.FixedUpdate), BaseMountable.cs:885-887 `else if
  (baseMountable.isSpawned) { baseMountable.VehicleFixedUpdate(); }`; MagnetCrane.cs:222
  `animator.updateMode = AnimatorUpdateMode.Fixed;` and :471 `UpdateAnimator(UnityEngine.Time.fixedDeltaTime);`
  (the trajectory's step = that VehicleFixedUpdate plus the Animator's fixed step). Unity runs a frame's fixed
  steps before Update, where a command spawn lands, so the spawn frame's own steps don't count. Ours runs Inbound
  (schedule/mod.rs:74-75) before the fixed chain, so `animator_step` skips `creation_frame == SimTime.frame`
  (fix after 5bfca7218; that sha counted one step early). TODO(exact): a spawn inside vanilla's FixedUpdate.
- Design: `CranePoses { steps, period, parts: (part, [(first step, chain)]) }`; `pose(i, n)` maps n past `steps`
  back by whole periods (period 0 → step 1); `moves_at(n)` = a part's chain entry changed; rsf-server
  `entity::colliders` branch `target_colliders::parts(..).or_else(crane_colliders::parts)`; `animator_step` at
  the end of `vehicle::engine::fixed_step`, net id order, `move_colliders` on a move.
- Step 4 plan (done: § Step 4): DynamicSet keeps an `AabbPruner` (Mutex) of colliders on a root Rigidbody
  (`PrefabInfo.components.rigidbodies` holds `""`); add/remove/set_geom → add/remove/mark_dirty (inflated);
  `after_sync` once per fixed step after `weapons::fixed_step`; `near_box` = non-body hits in slot order
  (TODO(exact): BVHPruner), then body hits in `visit` order (`flush_updates` first; rank cache by version).
  Body moves via set_geom, not remove+add. TODO(exact): child Rigidbodies, `$active`, shape creation order,
  boot pruner phase. Crude Vis stays known.
- Results (2026-11-24):
  - truth-ab: 222 same; livestock-spawninit rerun on 8d9091774 (r4 pin; `truth-ab2/`) same, control first.
    components.json INSTALLED (cp .tmp + mv; old one `components.json.bak-20261124`).
  - log-ab (7eb23e6c4 vs 77c0bd69d): 0 DIFF, coverage included (spawninit discounted: the master merge changed its
    toml mid-run; never merge while a job reads the tree).
  - crane-ab (685aa29b1 + staged `.crn` vs 10c227d26): control 0 DIFF; 2 entries changed, 25 coverage-only.
    worlditem-spoil: too_far 1153 → 10 (vanilla 24 forced positions), crane NoClip lines 13 → 0, snapcount L1
    133 → 36 (99 pairs moved, 1 worse), state differences 81 → 80, probes equal: better. alloweditems-crateuid-s7:
    IsSeatClipping probes 73 paired + 1 vanilla-only → 74 paired, L1 0 → 0, state equal: better.
  - `.crn` not installed: waits for the coordinator to accept push 3.
- Install after acceptance: craneposes.json → out/truth/26139947/, `.crn` → out/physics/26139947/ (cp .tmp + mv).
- Staged, not installed: `out/truth-stage/physorder/truth-26139947/` (installed truth + new components.json, byte
  diff = only Rigidbody records added), `out/truth-stage/physorder/craneposes.json`.
- Install (after the pins land, A/B clean): `cp <staged> out/truth/26139947/<f>.tmp && mv` onto `<f>`, old one kept as
  `<f>.bak-<date>`; craneposes.json has no consumer until the bake sidecar lands (its own staged rebake + A/B).

## Step 4 (push 239ca7d6d on 90e3ab245): dynamic pruner wired

- Shape: docs/physics/NATIVE-ORACLE.md § Pruner order, "Dynamic pruner" bullet. Membership:
  `entity::collider_bodies::in_dynamic_pruner`. In-place moves: `move_in_place`. Ordered owners:
  `PhysicsWorld::overlap_owners_ordered`. Unit test `world::dynamic::bodies::tests` replays
  adds/moves/removes/steps against a reference `AabbPruner`.
- Tests: rsf-physics `world:: pruner_aabb::` 17 pass. rsf-server vectors: 2007 pass, 211 known, 0 fail
  (hurt-crude #48/#49/#97/#98 still KNOWN; reason text updated). Server named tests (explosives,
  ballista, explosive_fall, event_world): 49 pass. Prepush PASS.
- A/B (`<scratchpad>/physorder/step4-ab.sh`, out/physorder/step4-ab*; A = 90e3ab245, B = 239ca7d6d): control
  0 DIFF. det-spawns.jsonl differs in all 223 entries only in `site` (entity/mod.rs line +1). Real changes:
  33 entries, all with an equal verdict (differ/kicked/unmapped/causes), snapcount L1 equal (0 moved),
  too_far equal.
  - Order inside action windows, inversions to vanilla (`orderdist.py`, `replay actions --all`), A → B:
    better in 10: attacked-fireball 5967→5304, combat-bites-s4 26291→26260, decay-vehicles-s20 7454→7358,
    gather8-reach-w1 5606→5571, inv5-beartrap-s31 12498→12345, itemphys-poses-s10 6434→6386, mortar-r6
    447→323, siege-wire-s4 15311→15251, sja2-firespread-s35 30851→30737, vehicles-gunpairing 26291→26260.
    Worse in 1: sja2-flamepin-s10 32977→33853. The rest are equal on this measure.
  - Worse cause: FireBall radial damage (`fireball_damage.rs:60`, Vis.Entities) over several players. All
    are bodies, so their order is our pruner's, which differs from vanilla's. A's net-id order happened to
    match. Inputs pinned as TODO(exact): pruner state before the window, per-step move/sync interleaving.
  - Content changes (mutate-r4/r6, siege-wire-s2/s3/s4, inv2-corpsepair-s3, mount-staletick,
    vehicles-ramupdate): only `generic_world` (dropped item) snapshots and RPC 0xd42a3d33 to them change.
    item_drop has a root Rigidbody, so their colliders now sort after statics and move in place. Not
    scored against vanilla: no idmap pairing for window-spawned items.

## Dynamic ray walk (push 5, pure): `pruner_aabb::{ray, tree_refit}`

- `AabbPruner::cast(origin, dir, &mut dist, sweep_extents, hit)`: AABBPruner.raycast/sweep: `AABBTreeRaycast`
  (GuAABBTreeQuery.h:126-245) over the main tree, then the bucket core's trees 0 and 1 (each walk starts a fresh
  `RayAABBTest` at the current distance). Both children hit: `dot(c1 − c0, 2·dir) > 0` (summed `(x+z)+y`) → child 0
  first, child 1 pushed. A leaf of 2+ prims box-tests each against the pool box; a hit shrinks the distance and the
  test's segment. `sphere_sweep_box` = ShapeData's pruner AABB (`(0 + r)·1.01`, then centre/extents).
- Main-tree boxes: build boxes (`minps/maxps` as `subdivide`), `markNodeForRefit` on in-tree updates and removals,
  `refitMarkedNodes` at every commit (highest index first; empty leaf = (E, −E), E = √(0.25e33)). The rebuild's
  staging as SqAABBPruner.cpp:380-500/600-670: the progressive build flattens at NEW_MAPPING, whose fixups so far
  invalidate the new tree before FULL_REFIT's `fullRefit` (pool boxes); later fixups mark + invalidate at the swap;
  updates during NEW_MAPPING/FULL_REFIT queue in `mToRefit` (marked at the swap; `release` keeps it). Updates in
  LAST_FRAME aren't recorded, so the new tree keeps their stale box until the next mark (PhysX's behaviour).
- Oracle: crates/rsf-physx `pruner-order-check --casts N` (`rsfpx_pruner_cast`: the real `AABBPruner::raycast` /
  `sweep` with a callback shrinking the distance on a third of the payloads, splitmix64). Rays from ±30 m around a
  cluster, mostly aimed through it, 10 % unbounded; half sphere sweeps r 0.05–4. 65 seeds × 3,000 steps × 12 casts
  per query step: 334,620 casts, 2,105,300 visits, visit order and final distance bit-equal, sweep box bit-equal to
  ShapeData's; the full-order and subsequence overlap checks still equal on every seed. (A first run caught the
  child order inverted.)

## Capture requests (queued; need a vanilla server)

1. Dynamic AABBPruner layout: extend tools/truth `PxPruner.cs` to the AABBPruner (vtable GOT 0x222e228;
   field offsets from crates/rsf-physx SqAABBPruner.h): pool order, main tree, bucket trees, rebuild phase,
   at a replay's window start. Fixes sja2-flamepin-s10's worse (pre-window state) and the hurt-crude knowns.
2. Static BVHPruner dump of the regress world (`task physics:pruner` on proceduralmap.2000.2026, the bigmap
   save): only m2 (1000.12345) has one, so regress casts stay terrain-first and the b2 port can't place
   entity statics there.

## Cast wiring (7666c146d) and b2 into StaticTree (f3cfdc08a)

- 7666c146d: `World::cast` takes entity colliders off a body first, then bodies through
  `DynamicSet::cast_bodies` → `Bodies::cast` → `AabbPruner::cast` (flush first), starting from the shrunk
  distance (a sweep's clamped to 1e8, NpSceneQueries.cpp:736-738); each nearest hit shrinks the walk. Unit
  test `casts_meet_bodies_in_the_pruners_ray_order` (raycast_all order = reference `cast` order).
  A/B (`<scratchpad>/physorder/ab.sh`, out/physorder/cast-ab*, A = 98fd12833): control 0 DIFF, A/B 0 DIFF
  in all 228 entries, coverage included. Open: nearest-hit keeps strict `<` + the fitted part-tie rule
  (docs/physics/ORACLE.md § Exact ties), while PhysX's MultiQueryCallback takes `<=` (NpSceneQueries.cpp:549: the later
  visit wins an exact tie); with the walk order ported, that rule may now be replaceable. Untested.
- f3cfdc08a: `StaticTree` = `B2Tree::from_nodes` (dump's allocated nodes; the rest on the free list in index
  order, TODO(exact)) + per-node `Leaf`. Each `DynamicSet` holds a copy (`dynamic/statics.rs`); a non-body
  insert claims the capture's solid entity leaf of its kind/layer whose box fits (`pruner/entities.rs`,
  same `fit` as statics), else CreateProxy (inflated AABB, TODO(exact) shape bounds); remove = DestroyProxy;
  a bounds change = MoveProxy. Casts visit `Leaf::Entity` in tree order; without a tree, slot order.
  Unit test `an_entity_collider_takes_the_captures_leaf_else_a_new_proxy`. Only m2 has a dump; the
  regress world doesn't (capture request 2), so the regress A/B checks only that nothing else moved:
  out/physorder/b2-ab* (A = 7666c146d), control 0 DIFF, A/B 0 DIFF in all 228 entries.
- m2 dump (pruner.1000.12345.txt): 1,254 solid entity leaves to claim (217 entity triggers stay Skip).
  Measured (d6df6ef20, shutdown line `pruner tree entities`, events28-keycard): 710 took a capture leaf,
  3833 new proxies (every insert, re-inserts included), 544 capture leaves untaken.
- df3ad0ec7 (reverted f56dcbd9d): nearest `<=`, fit removed. A/B vs a79c2dc36: control 0 DIFF, 40 DIFF, totals
  and snapcount equal; of EntityPosition positions one side alone sent, 1840 (fit) vs 339 (`<=`) are in
  vanilla's tap (22 entries fit closer, 8 `<=`, 10 even; out/physorder/tie-epmatch-pos.txt). All 40 boot
  without a tree, so entity colliders off a body come in slot order and `<=` takes the later slot, not the
  later b2 visit. Next: a pruner dump of 2000.2026, then the `<=` A/B again.
- 45fa86873: overlaps order entity colliders off a body by `StaticTree::overlap_key` (BVHPruner::overlap
  0x1f90f10, child1-first preorder). A/B vs a79c2dc36 (with the two above, out/physorder/ovl-ab): 0 DIFF,
  events28-keycard included.

## Open / next

- Regress-world dump (`task physics:pruner` recipe on out/m2-26139947-2000's map + save, private clone):
  staged out/physics-stage/physorder/26139947/pruner.2000.2026.txt (44,172 leaves; on boot 30,300 matched,
  777 unmatched, 3,754 statics outside; entities 8,768 claimed, 228 capture leaves untaken). Install:
  out/physics-stage/physorder/install.sh. A/B with the tree, fit in (out/physorder/tree-ab2, A = 9daada668
  without it): 8 DIFF, all equal totals; the moved bytes are same-frame EntityDestroy order, equal
  inversions to vanilla. The first run panicked in `near` (a 1e30 pose's saturated cell): 9daada668.
- `<=` on the tree (out/physorder/tie-tree-ab, both sides on the tree): 42 DIFF, totals equal; EntityPosition
  positions in vanilla's tap 4161 (fit) vs 370 (`<=`), 37 entries fit closer, 1 `<=`. Worse: the fit stays.
- fix-overlaporder: overlaps walk the static tree in BVHPruner::overlap order (`StaticTree::walk_overlap`;
  terrain, map statics and entity colliders interleaved), then statics outside the tree, then bodies;
  `overlap_owners_ordered` takes owners first-seen from the same walk (was: by owner id). A/B vs bcdf8b9d9
  (out/overlaporder/ab): 14 of 263 reorder only, all metrics equal; first reordered frame vs vanilla's tap,
  inversions 1134 → 1114 (8 toward, 4 even, 2 away: sja2-flamepin-s10, vehicles-ramupdate). combat3-groundwatch-s40's drumkit/autoturret
  GroundWatch order is unchanged by it: next suspect is when static moves flush against the map entities.
- Box sweeps and trigger casts still take body colliders in overlap order (`sweep_triggers`, the box
  sweep's `near_box`): the same walk with the box's ShapeData AABB.

## Files read

- out/physx/src/physx/source/scenequery/src/SqAABBPruner.cpp:93-848 (add/update/remove/overlap/commit/buildStep)
- SqIncrementalAABBTree.cpp:96-800, SqIncrementalAABBPrunerCore.cpp:49-277, SqExtendedBucketPruner.cpp:225-520,710-776
- SqAABBTree.cpp:59-314 (FIFO, flatten, progressiveBuild), SqAABBTreeUpdateMap.cpp:40-197, SqPruningPool.cpp
- geomutils/src/GuAABBTreeBuild.cpp (split = node-box centre, Pos = greater first), GuAABBTreeQuery.h:59-120
- SqSceneQueryManager.cpp:110-180 (dirty list), 286-500 (add/remove/afterSync/flushUpdates)
