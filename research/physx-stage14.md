# PhysX stage 14: the step-96 "jump" was the probe; merge order; vehicle plan (2026-11-11)

Answers (gitignored): `out/physx/s14/bp{1..4}-answers.txt`, four bigmap boots of pile-r1
(`out/physx/s13/pile-cases.txt`, `RSF_DROP_IDS=1 RSF_DROP_CORE=1 RSF_DROP_QUIET=…`), plus the
stage-13 boots re-read. Context: physx-stage13.md.

## Step 96 (task 1)

Vanilla's woods do not move at 96. The `s`/`xs` lines (Unity's Rigidbody API) are continuous;
only the native `core` lines jump, and so do the `ids` lines after the first merge.

- A merge (`DroppedItem.OnDroppedOn`) kills the absorbed stack. Rust pools the entity: its
  GameObject is deactivated, the PhysX actor leaves the scene, and the Rigidbody object lives on.
  Its stale sim still passes `PxIds.SimOf`, so the killed body printed a pose (the "hundreds of
  metres") instead of `core … ?`, and drop-spike never removed ours.
- `PxIds.Find` cached the first offset in the native Rigidbody that held a valid sim. When that
  scan ran past the object's end, it hit the neighbouring Rigidbody's actor and cached that slot:
  each body's `core` and `ids` line then read the previous body's. In bp2 (s13) this happened at
  the merge. In s14 boots 1–2 it happened at the case's first `ids` line: every forced RigidSim
  ID was the previous body's.
- Fix (tools/truth `PxIds.cs`): a Rigidbody's sim must hold its `worldCenterOfMass` (1 mm), and
  a deactivated or destroyed body prints `?`. Boots 3 and 4 ran with it. Boots 1–2 and s13 bp2
  were re-read offline: IDs from the pool rule (below), the merged body marked gone.
- Pool rule (holds in all 4 boots): a spawned item takes the **second** free RigidSim ID of the
  `pool-pre` line. The first is taken and given back within the spawn (presumably the world
  model's collider as a static before the Rigidbody is added).

Nothing vanilla does at 96 needed porting. `CheckValidPosition` (on positional network updates)
and `SleepCheck` (parented items only) do not touch these bodies.

## pile-r1 (forced IDs, merges modelled)

| Boot | result |
|---|---|
| s14 bp1 (IDs re-read) | all 6 bodies bit-exact over all 261 steps (wood 1 merged into wood 2 at 95) |
| s14 bp2 (IDs re-read) | 4 bit-exact; bandage sleeps at 140 vs vanilla 141, wood 2 splits at 145 from it |
| s14 bp3 | all 6 bit-exact |
| s14 bp4 | 5 bit-exact; the merged wood's state at its kill step 1 ulp off (end 0 m) |
| s13 bp2 (re-read) | 4 bit-exact; wood 1 and stones sleep at 133 in vanilla, not in ours |

The splits left are one-step sleep timings at a wake (bp2 140/141, s13 bp2 133, s13 cd's corpse
193/194). Candidate: IslandSim node indices. They come from vanilla's body history, as RigidSim
IDs did, and are not forced; they order island activation and deactivation.

## Merge order within a touching pair (task 2)

`RSF_PX_CONTACTS=1 drop-spike` prints `touch <step> <a> <b>`: each dynamic pair whose touch
began, in PhysX's actor order. In all ten boots with a wood merge (s14 bp1–4, s13 bp1–3,
s12 quiet, quiet2, cd; wood 1 killed in 5, wood 2 in 5), the body vanilla killed is **actor 0**
of the pair's touch report, on the step it was reported. That is what fix-itemmerge assumed:
`OnCollision` runs on actor 0 first, so actor 1 absorbs actor 0. Actor 0 is always the body
with the higher RigidSim ID (all ten boots, IDs by the pool rule).

Repro `out/botfarm/physx14/r1` (`data/repro/ammo-merge.txt`, own clone, BodyTap `rid`): three
pairs (rifle 20+20 and shotgun 10+10 cross a size and re-drop, pistol 10+10 does not). In all
three, vanilla's earlier stack, the one at rest, is absorbed by the falling one: its RigidSim ID
is the higher (63704 > 63533, 63533 > 63514, 63515 > 63508; IDs are recycled LIFO, so a later
spawn often gets a lower one). The rule holds in 13 of 13 merges. Who survives therefore depends
on forced IDs: unforced, ours' IDs rise with spawn order and the falling stack would be absorbed.

Not done: fix-itemmerge had not reached origin/master by 03:40, so spike-physx is unmerged and
ours' side of the repro is not run. Prepared: `out/physx/s14/events.cpp` (gitignored), one
PxSimulationEventCallback per world that both collects touch-found pairs (itemmerge's
touches.cpp) and, with `RSF_PX_CONTACTS=1`, the contact dump (contacts.cpp), with
`rsfpx_events_attach/detach`. After the merge: replace both files with it, call attach after
`createScene` and detach after `scene->release()` in shim.cpp, keep both filter-shader flag sets.
Then check the repro: ours' merges come from PhysX only with pins off, and pins off also drops
the forced IDs that decide the order. That needs a way to keep launches/IDs pinned while merges
come from contacts.

## Vehicles (task 3)

Plan only: research/physx-stage14-vehicles.md. In short: every parked land vehicle (ModularCar,
Bike, Snowmobile, siege weapons), helicopters, horses, balloons and boats are dynamic bodies.
Cars, bikes, helicopters and horses use Unity's WheelCollider (PhysX 4.1.2's vehicle SDK, with
Unity's closed setup code; CarPhysics zeroes its friction and applies the tyre forces itself).
Trains move along their spline. The minimum for the batching gap (parked land vehicles still
settling after boot): bake vehicle Rigidbody/WheelCollider/material data, spawn them in
vanilla's order with its IDs, a PxVehicle bridge reproducing Unity's wheel setup, and
CarPhysics' parked branch with its sleep rule. About 2,300 lines over 4 stages. The full port is
6,000+ lines.

## Windows (`replay --server "+rsf.physx 1"`; no server change in this stage)

- physx11/r1: items 5, < 1 cm 2, median 0.141 m; corpses 2, median 0.0011 m (as stage 13).
- physx11/r2: items 5, < 1 cm 5, median 0.0023 m; corpses 3, median 0.0085 m (as stage 13).

## Next

- Merge master (itemmerge) and swap in events.cpp. Pin IDs but let contacts drive merges, then
  check the ammo repro on ours.
- The one-step sleep timings: read IslandSim node indices in vanilla and force them.
- Vehicles: S14a (bake + native-value oracle) per the plan.
