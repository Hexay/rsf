# PhysX stage 12: the woken body's pose is not re-rounded; quiet-world oracle (2026-11-11)

> Archived 2026-11-24: stage record; conclusions in docs/server/PHYSX.md § Results.

Answers (gitignored): `out/physx/s12/{core1,core2,act,quiet,quiet2,cd,cd2}-answers.txt`, seven bigmap
boots of pile-r1 alone (`pile-cases.txt`). Context: physx-stage11.md.

## Probes

- **PxsBodyCore and transform cache** (`RSF_DROP_CORE=1`; `PxIds.Cores`, `cpp/core_probe.cpp`):
  per step and around each spawn (`pre`/`sync` = before/after DropPile's Physics.SyncTransforms),
  every pile body's body2World, body2Actor, Transform pose, transform-cache entry, wake counters
  and `numCountedInteractions`. Ours prints the same lines (`RSF_PX_CORE=1 drop-spike`).
  Offsets: ours (`drop-spike --layout`, entries 21–27). They hold in Unity's build: the
  cache found Scene::mLLContext at shift 0. Scene::mContactDistance / mBoundsArray (ours 2072/2064)
  do not hold, and a ±64-byte scan found nothing valid, so the readout was dropped.
- **Active bodies** (`act <k>` lines): Scene::mActiveBodies with each body's RigidSim ID, owner type
  and position.
- **Quiet world** (`DropQuiet.cs`, `RSF_DROP_QUIET=ModularCar,Bike,RidableHorse,HotAirBalloon`):
  DropOracle waits until no dynamic body of those types is awake (cap `RSF_DROP_QUIET_S`).

## Findings

1. **No re-rounding.** Vanilla's body2World and the shape's cache entry stay bit-identical
   from the sleep step (17/19/20) to the wake at 37. The spawn's SyncTransforms does not touch
   them. For these items the cache entry equals body2World (shape at the CoM), on both sides.
   The stage-11 hypothesis is wrong: no Transform→setGlobalPose round trip runs while the body sleeps.
2. **The per-boot variance has a cause: vehicles still settling.** Three boots that started the
   oracle as soon as the server was up had 27–34 active bodies: ModularCars, Bikes and balloons
   moving cm per step. All three split the wood at step 9 (23–24 ulp), and vanilla's own step-9
   values differ between them. Ours can't reproduce that value: box partners give 34 ulp
   whatever their count (1–7), order (`RSF_PARTNER_FIRST`) or tilt, and partner iterations
   (`RSF_PARTNER_ITERS` 4–10/1, 3/2–4) give millions. The stage 10–11 boots (24 active)
   matched ours solo. With DropQuiet (0 vehicles awake, `active 1` = the drop itself), ours
   follows vanilla bit for bit:
   - `quiet` (waited 901 s): wood and stones exact through step **46**, past the pile contact at
     37. They split at 47 only because vanilla puts both to sleep there; ours does at 54.
   - `quiet2`, `cd`, `cd2` (waited 12–14 s): the wood is exact through 36, the stones split at 37
     (1 870 ulp). The two quiet trajectories differ from each other only through the forced RigidSim
     IDs and the trees that spawn per boot (in `quiet` the wood lands on a beech at step 4); ours
     follows each one.
3. **What is left: vanilla creates the wood–stones interaction two steps early.** Native
   `numCountedInteractions` in the quiet boots: vanilla's wood and stones each go 1 → 2 at step
   35 (`numBodyInteractions` 2 at 37, the touch); ours go to 2 at 37. Our broadphase bounds and
   contact distances per step are in `cd-ours.txt`. At the end of step 34 the AABB gap is 0.55–0.67 m,
   ours' margin 0.33 m (stones' speculative inflation |v|·dt + 0.01, wood 0.02). Vanilla's margin
   is about twice that. Not it: broadphase type (SAP/MBP/ABP all 37), swept CCD on speculative bodies
   (breaks step 4/9), counting ignored-layer pairs, initial wake counters. Two steps of an existing,
   empty contact manager (PCM manifold, sleep cluster factor) are a likely source of both the
   step-37 split in `quiet2` and the stage-11 "separations as if re-rounded".
   In `quiet` the interaction counts also differ: ours counts trees layer 30 near the drop, and
   the stones' cluster factor resets its wake counter at 43 (0.5875 with ni 3). That explains the
   sleep at 54 vs 47. Vanilla's counts weren't read in that boot.
4. **Partner batching (task item 3).** In a live server every awake vehicle on the map shares the
   drop's solver task. Their contacts decide whether the drop lands in a 4-wide block. Our box
   partners don't reproduce the lane result (finding 2), so kinematic replicas from the tap would
   not reproduce it either: a kinematic body touching statics makes no contact constraint. Exact
   piles next to awake vehicles need those vehicles as real PhysX bodies with their contacts.
   That is the vehicle port, not a pin.

## Pile-r1 ends (ours vs vanilla, forced IDs)

| Boot | wood | stones | bandage | wood 2 | backpack | corpse |
|---|---|---|---|---|---|---|
| act (31 active) | 2.5 cm | 2.7 cm | 2.3 cm | 3.1 cm | 21 cm | 3e-5 m |
| quiet | 5.4 mm | 1.1 cm | 1.6 cm | 22 cm | 47 cm | 3e-4 m |
| cd (quiet) | 2.0 mm | 7.0 mm | 3.8 mm | 42 cm | 4.9 cm | 1.5e-5 m |

Wood 2 (step 86) is frozen in vanilla from 94/95 on: `DroppedItem.OnDroppedOn` merges it into the
first wood (stage 9). The oracle's bodies can merge; ours never do, so its later bodies hit a body
vanilla no longer has.

Repro windows (server path unchanged in this stage; merged master incl. cbc79822 saved-bag
launches): physx11/r1 items 5, 2 < 1 cm, median 0.140 m, corpses 2, median 0.0011 m; physx11/r2
items 5, 4 < 1 cm, median 0.0042 m, corpses 3, median 0.0085 m; physx8/r1 and r2 as stage 11.
All equal to stage 11.

## Next

- Read Unity's Sc::Scene contact distance / AABB-manager arrays (find the layout from
  `UnityPlayer.so`, or by scanning for the drop's element ID), so the early pair can be traced
  to an inflation or a bounds rule.
- Run piles with merging off in the oracle (a Harmony prefix on `DroppedItem.OnDroppedOn`), or
  model merges.
- Oracle runs: always `RSF_DROP_QUIET`.
