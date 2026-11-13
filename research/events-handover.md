# Events handover (fix-events10)

State of the scheduled-events port (research/porting-plan.md system 6). Docs: docs/server/EVENTS.md
(cargo ship, CH47, Bradley scope), docs/server/HELI.md, docs/physics/PHYSICS.md § Load-time
destroys, § Sphere sweeps.

## Done

- Cargo ship (`events/cargo/`), CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10: load-time destroys in the bake (`RandomDestroy`, `DestroyIfInMonumentNoBuildZone`;
  `colliders5.bin`, `DSTR`), every map-statics reader on `rsf_physics::map_placements`.
  `scene-diff` m2 ours-only 101 → 23, bigmap 468 → 86, no new missing.
- fix-events10: PhysX scene layer for static capsule sweeps (`PxSegment`, clip + far-start shift).
  `CAPS=1 mesh-sweep-check`: distance mismatches vs PhysX 4.1.2 16,395 → 1,549 of 21,952 hits.

## World checks

fix-events9 → fix-events10, colliders5 + capsule scene layer (`task events:world`, `event_world::*`):
airdrop 67/67 → 67/67, cargo 11763/11763 → same, ch47 6081/6081 → same, heli main 1855/2660 →
same, guns 151/166 → same, strafe 170/314 → same, flee 240/482 → 249/482.

## Next

1. Static capsules vs vanilla: the harbor_2 pole sweep (HELI.md Known gaps, cast bits there).
   Vanilla's distance is below both ours and 4.1.2's. Matching 4.1.2's direction-0 ends was
   tried and is worse (PHYSICS.md § Sphere sweeps). UnityPlayer.so ships Facepunch's "PhysX-Custom"
   build (strings in the binary), so the next step is disassembling its
   `sweepCapsuleCapsule`/`intersectRayCapsule` (objdump; see memory unity-rotate-sincos for the
   method).
2. Bradley: nothing ported yet; plan and method map in research/bradley-recon.md.
3. Cargo scientists: 14 `NPCSpawner`s per layout, `SpawnInitial` at 1 s, dropped onto the hull and
   parented by its `TriggerParent`s; needs the ship's colliders (moving).
4. Remaining `scene-diff` ours-only: vine swinging trees (bigmap), oil rig box/capsule groups,
   harbor_1/2 parts; `autoFindMonument` tags bake no monument name.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`).
- Captures without `RSF_DET_RANDLOG=1` cannot be world-checked.
- Cargo check's unmatched `EntityFuelSystem.HasFuel` draws at f346/f406: vanilla's census has
  HasFuel at 344/352 and 402/410, so it is a fuel drawer's `nextFuelCheckTime` phase (vehicles
  code, since master's vehicles merge), not cargo; the score is unaffected.
- `task physics:bv4` must run per library file (`colliders5.bv4`); it was broken (`-p rsf-physx`
  is not a workspace member), fixed to `--manifest-path`.
- A `DestroyIfInMonumentNoBuildZone` sees only monuments spawned before it (World.Spawn slices):
  PHYSICS.md § Load-time destroys.
