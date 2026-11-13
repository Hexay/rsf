# Events handover (fix-events11)

This is the state of the scheduled-events port (research/porting-plan.md system 6).

Docs:
- docs/server/EVENTS.md: cargo ship, CH47.
- docs/server/BRADLEY.md.
- docs/server/HELI.md.
- docs/physics/PHYSICS.md § Load-time destroys and § Sphere sweeps.

## Done

- Cargo ship (`events/cargo/`) and CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10:
  - Load-time destroys are in the bake (`colliders5.bin`).
  - PhysX capsule scene layer.
  - `scene-diff` ours-only: m2 101 → 23.
- fix-events11, Bradley (`events/bradley/`, BRADLEY.md):
  - Road spawn, `RuntimePath`/A* patrol and hunt, and steering/throttle.
  - Targeting and turret aim (native `RotateTowards`), coax/top-turret `FireGun`, cannon shells.
  - Damage/death with gibs, fireballs and crates; healing.
  - The hull pose is pinned from probe records.
- fix-events11 also fixed shared code:
  - `rand::inside_unit_circle` takes 2 census draws and `inside_unit_sphere` takes 3.
  - The event world harness maps tags to vanilla ids (`VanillaIds`).

## World checks

Run with `task events:world`; the Bradley checks alone with `task bradley:world`.

| Check | Score |
|---|---|
| bradley (new) | 2065/2065 |
| bradley guns (new) | 429/429 |
| airdrop | 67/67 |
| cargo | 11763/11763 |
| ch47 | 6081/6081 |
| heli main | 1855/2660 |
| heli guns | 151/166 |
| heli strafe | 170/314 |
| heli flee | 249/482 |

All except the two Bradley checks are unchanged from fix-events10.

## Install at merge

- `out/truth/26139947/bradley.json` is already in place. It is a new file that no one else
  reads.
- The staged copy is `out/events11/truth/bradley.json`.

## Next

1. Bradley gaps (BRADLEY.md § Gaps):
   - The `RoadBradleys` event trigger.
   - Scientist deployment. It needs Gen1 NPC server wiring, see the next item.
   - `AvoidObstacles` with two Bradleys.
2. Cargo and Bradley scientists are blocked on rsf-npc. `crates/rsf-npc` (fix-npc1/2, AI.md
   § Gen1) has brains but no server wiring yet: no spawn of a `ScientistNPC` with a brain, and
   no tick hook. Events needs these, without touching rsf-npc internals:
   - Spawning a brain-driven `ScientistNPC` at a position or parent: `NPCSpawner` and the
     Bradley `ScientistSpawnPoints`.
   - A per-frame brain tick, ordered with `events::fixed_update`.
   - Navmesh queries off the moving cargo hull: `TriggerParent` local space.
3. Static capsules vs vanilla: the harbor_2 pole sweep (HELI.md Known gaps).
   - UnityPlayer.so ships Facepunch's "PhysX-Custom". Disassemble its
     `sweepCapsuleCapsule`/`intersectRayCapsule` with objdump, using the same method as
     `math::unity::native_vec` (icall offsets in `unitymath_icalls.json`, memory
     unity-rotate-sincos).
4. Remaining `scene-diff` ours-only:
   - Vine swinging trees (bigmap).
   - Oil rig box/capsule groups.
   - harbor_1/2 parts.
   - `autoFindMonument` tags bake no monument name.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`).
- Captures without `RSF_DET_RANDLOG=1` cannot be world-checked.
- Scenarios whose invoke order matters within a frame need `RSF_DET_INVOKES=0-<frames>`
  (`det-invokes.txt`, `census::InvokeOrder`).
- Cargo check's unmatched `EntityFuelSystem.HasFuel` draws come from the vehicles fuel phase, not
  from cargo. The score is unaffected.
- A body with interpolation (Bradley): `Update` sees the interpolated pose, not the FixedUpdate
  pose (BRADLEY.md § Pins).
