# PhysX stage 11: vanilla's actor lifecycle, RigidSim IDs recorded and forced (2026-11-11)

> Archived 2026-11-24: stage record; conclusions in docs/server/PHYSX.md § Results.

Answers and windows (gitignored): `out/physx/s11/{ids,ids2}-answers.txt` (two bigmap boots of the
stage-10 case file with the ID probe), `out/botfarm/physx11/r1`, `r2` (repro drops.txt, then
`--keep-bodies`, BodyTap with `rid`). Context: physx-stage10.md.

## Probe: vanilla's PhysX internals from C# (`tools/truth/src/PxIds.cs`, `RSF_DROP_IDS=1`)

Unity exposes no actor IDs, so the oracle reads them: `Object.m_CachedPtr` → scan the native
Rigidbody/Collider for a pointer whose `PxRigidActor → Sc::*Core → mSim → mCore` walk points back
to the core (or a PxShape's `mActor`), then `RigidSim::mRigidId`, the element IDs and the scene's
pools. Reads go through `pread` on /proc/self/mem, so a wrong guess fails instead of crashing.
Offsets come from ours (`drop-spike --layout`, `cpp/ids.cpp`); they all hold in Unity's
PhysX-Custom except Sc::Scene's ID trackers, 16 bytes later (4304, found with the `trackers`
line: constraint 56 IDs, shape 84,197, rigid 81,067, element 84,439).

## Inventory (quiet bigmap, oracle boot, before any case: `census` lines)

- **Rigid pool**: 81,067 IDs handed out, 30,001 of them free. About 51k live actors. The free
  list is LIFO, filled by the world's load and spawn history.
- **Statics**: 31,166 map colliders (plus 2,224 map triggers); entity statics by the thousand:
  TreeEntity 3,831, DiveSite 2,351, JunkPile 1,680, bush triggers 1,050, NPCDwelling 1,034,
  LootContainer 896, Door 866, ResourceEntity 861, CollectibleEntity 691, ore 518, ….
  Each enabled static collider is its own actor (IDs read for all but 72 of 46k colliders).
- **Dynamic Rigidbodies**: 70 (ModularCar 12, Bike 10, RidableHorse 8, ItemPickup 27,
  MotorRowboat 4, HotAirBalloon 4, crates/crane 5). **Kinematic**: 69 (JunkPileWater 31,
  TrainEngine 12, ScarecrowNPC 8, vendors/mission NPCs 12, harbor crane containers 4, …).
  Players get a kinematic Rigidbody (`BasePlayer.AddPlayerRigidbody`).
- **Active bodies** during the cases: 22–25, one kinematic. PhysX 4.1 rolls active islands into
  one solver task up to `solverBatchSize` (128) bodies (DyDynamics.cpp), so every awake body is
  in the drop's task; most have no contact constraints (boats, balloons), and the single cases
  stay bit-exact, so they rarely share a SIMD block with the drop.
- **Drops reuse IDs**: in the oracle every body took a recycled ID (42460–42477, the pool's
  current did not move); in window r2 launches got 64610, 3635, 34419, 10950, 37300, and a
  later launch took a killed body's 64610. A body's ID can change after its launch (r2 ent
  24915: launch 64605, start save 50464).

Consequence: ours cannot reach vanilla's IDs by creating actors in vanilla's order. The history
covers every collider enabled since boot, and ours loads statics per cell. So vanilla's ID is
recorded per body and forced.

## Reproduction in ours

- `rsf_physx::ids` / `cpp/ids.cpp`: read our IDs and pool, force the next actor's ID
  (`force_rigid_id`: pushed on PhysX's free list), and keep unforced actors at
  `UNFORCED_BASE` (2²⁴) and up, so a forced ID never collides. Only the order between two
  dynamics matters (statics are always pair member B).
- BodyTap `launch` / `save_body` carry `"rid"` (tools/tap links PxIds.cs). The replay passes it
  through (`clock_ticks`). The server (`item_physics::physx::ids`) forces a recorded body's ID
  and purges low free IDs after each step.
- DropOracle `ids` lines → `Case::rigid_ids`; `drop-spike --vanilla-ids` forces them.

## Findings

1. **Pair order fixed.** pile-r1 with vanilla's IDs: step 37's dynamic pair is (wood, stones) as
   in vanilla, without the stage-10 `--free-ids` hack; geometry of that pair exact.
2. **Partner contents don't matter, only batching.** `--partners 3` vs 7, partner grounds
   tilted (`RSF_PARTNER_TILT`): identical results. A lane's value depends on whether its
   constraint is in a 4-wide block, not on its partners.
3. **Edge/element history doesn't matter** here: `RSF_CHURN=1…9` (bodies landing and leaving
   before the case, recycling island edges and broadphase handles) leaves every bit unchanged.
4. **The 6e-5 m separation (stage 10 item 3)**: the wood sleeps 19/20–36 (pose frozen = its
   last integrated pose), the stones wake it at 37, and its terrain manager (destroyed at sleep,
   `ShapeInteraction::onDeactivate_`) is rebuilt. Ours' separations at 37 are the same with
   either pair order and partner set: they are pre-solve, so the narrowphase input differs. Positions and normals
   are exact; the separations differ by 1–4 position ulps at |x|≈256, |z|≈442 (1.5e-5 / 3e-5 m)
   along the normal, as if vanilla's body2World (not the actor pose, which reads back
   exact) were re-rounded. Not it: contact offsets (both 0.01), re-setting the sleeping body's
   pose at DropPile's `Physics.SyncTransforms` (`RSF_RESYNC=1|2|3`), speculative CCD off,
   contact cache, stabilization. Open; next probe: read the woken body's `body2World` and
   transform-cache entry natively (PxIds' walk reaches the BodyCore).
5. **Vanilla's sleep step varies per boot too**: wood sleeps at 19 (boot `ids`) or 20 (s10, `ids2`).
   Ours follows each boot (its `near` statics differ), the rest of the pile splits at 37 in all
   three.

## Re-measured (stage 10 → now)

| Case | Items (n, <1 cm, median) | Corpses (n, <1 cm, median) |
|---|---|---|
| physx8/r1 (no rid) | 5, 3 → 3, 0.008 → 0.008 m | 2, 2 → 2, 0.0000 m |
| physx8/r2 (no rid) | 5, 4 → 4, 0.008 → 0.008 m | 3, 3 → 3, 0.0000 m |
| physx11/r1 rid stripped → forced | 5, 0 → 2, 0.050 → 0.140 m | 2, 2 → 2, 0.0011 m |
| physx11/r2 rid stripped → forced | 5, 3 → 4, 0.009 → 0.004 m | 3, 1 → 2, 0.040 → 0.0085 m |

Oracle boot 3 (`ids2`): rawbox-tilt step 8, item-wood and rawbox-tilt15 exact; pile-r1 every
body's first split unchanged (wood/stones 37, then each later body's first touch of the pile).
Ends with vanilla's IDs: wood 1.4 → 1.7 cm, second wood 20 → 6.3 cm, backpack 52 → 11 cm.
