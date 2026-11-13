# Events handover (fix-events13)

This is the state of the scheduled-events port (research/porting-plan.md system 6).

Docs:
- docs/server/EVENTS.md: cargo ship, CH47.
- docs/server/BRADLEY.md.
- docs/server/HELI.md.
- docs/physics/PHYSICS.md § Load-time destroys, § Sphere sweeps, § Native oracle.

## Done

- Cargo ship (`events/cargo/`) and CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10: load-time destroys in the bake, the PhysX capsule scene layer, `scene-diff`.
- fix-events11: the Bradley (`events/bradley/`, BRADLEY.md).
- fix-events12: `RoadBradleys.RunEvent`, `AvoidObstacles`, Bradley scientists (Bradley side), the
  native PhysX oracle.
- fix-events13:
  - Static capsules bit-exact: live PxShapes read through the truth mod (`PxShapes.cs`) show the
    shape-local pose is the identity and the actor holds `TransformPoint(center)` and the
    sequentially normalised `rotation × turn` (turn signs were flipped in ours). PHYSICS.md
    § Sphere sweeps, capsules. Heli guns check now exact. Re-posed capsules (`place_part`: gun
    nodes) keep the old form: the static one broke the guns' anchor snap (regress estvel-tickdt).
  - `probe --batch` casts through `new Ray` like the oracle (one more managed normalisation).
  - Bradley road: the m2 pedal bike (#2543) blocked ours' trace (vanilla shoves it). The scenario
    kills it first; recaptured out/events13/road2. The turret convex follows `mainTurret`'s yaw
    (`bradley/hull.rs`).

## World checks

| Check | Score |
|---|---|
| bradley / guns | 2065/2065, 429/429 |
| bradley road | 880/880 (out/events13/road2) |
| bradley crew (live brains) | NPC combat, owned by the NPC agent |
| airdrop, cargo, ch47 | unchanged (exact) |
| heli main / guns / strafe / flee | 1868/2660, 166/166, 186/314, 249/482 |

## Install at merge

- Nothing: fix-events13 adds no truth (fix-events12's bradley.json is installed).

## Next

0. **bradley_crew** (36/761, Bradley side): vanilla fires one more coax shot at t = 3.8125 s
   (`numCoaxBursted` 11 vs 10, `nextCoaxTime` 3.8625 vs 3.8). Ours' `VisibilityTest` fails there:
   both the eyes and the feet `IsVisible` rays from p1 (10, 20.66, −112) to the moving turret hit a
   tree (layer 30, ours net id 2340) at (9.21, 20.33, −116.27), 4.34 m out; vanilla's rays pass
   for one more tick. So it is the tree collider's geometry or pose (capsule? the save tree's
   placement), not the coax logic. Next: print the tree's geom and prefab, compare it with
   vanilla's collider (truth physics oracle / `scene-diff`).

1. **Sphere vs box sweeps** (heli strafe/flee): the strafe check's first diff (dump 18; per-frame
   capture out/events13/strafe-dbg, frame 320) is `GetAppropriatePosition`'s 5 m sphere cast
   down (`heli/places.rs`) landing on a flat box face of a dynamic entity at (177.73, ·, −113.67):
   the destination x equals the origin x, and the static-only `rsf-physics probe --cast` there
   hits terrain instead. Ours' point.y is ~1e-5 off. Box sweeps go through our generic GJK; PhysX
   runs `sweepCapsule_BoxGeom` → `gjkRaycastPenetration<CapsuleV, BoxV>` (source:
   out/physx/src/physx/source/geomutils/src/{GuSweepTests.cpp,gjk/GuGJKRaycast.h,gjk/GuGJKSimplex.*}).
   Transcribe it (SSE semantics: `V3Dot` pairwise, `V3Normalize` = a / sqrt) and check against the
   native oracle (find `sweepCapsule_BoxGeom` in UnityPlayer.so). The capsule oracle set's worst
   non-capsule buckets are boxes too (Cover, Collision, Posts at harbor_2). The flee check (dump
   11) is probably the same; confirm with a per-frame capture.
2. Rays: `PhysicsScene.Raycast` normalises twice (`direction / magnitude`, then `new Ray`) where
   `SphereCast` normalises once; `World::cast` does one for both. Worth a vanilla ray oracle run
   before changing it (n2 ≠ n3 for ~1.7 % of directions).
3. Cargo-ship scientists (Bradley ones are wired: `deploy::spawn_scientist` sets the AIRoot zone,
   `bradley/zone.rs`, and the overrides) (14 `NPCSpawner`s per layout, each with its own `VirtualInfoZone`,
   plus `TriggerParent` local space).
4. Remaining capsule misses (12 of 3,041): our lossyScale on mirrored chains.
5. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`).
- Captures need `RSF_DET_RANDLOG=1`, and `RSF_DET_INVOKES=0-<frames>` when invoke order matters.
- The event world checks replay the scenario lines vanilla's log ran, not data/scenarios: a new
  command needs a new capture.
- `rsf.call #<netid> Kill` works in both (save entities keep their net ids).
- `rsf.hit … Explosion` on the Bradley deals 35 % (its protection): 600 raw is 210.
- `tools/fixgate.sh` builds the working tree once it gets the build lock, which can be many
  minutes after you start it. Don't edit crates while it waits.
- A body with interpolation (Bradley): `Update` sees the interpolated pose (BRADLEY.md § Pins).
- The native `sweepCapsuleCapsule`'s first capsule is the shape, the second the swept sphere.
