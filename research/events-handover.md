# Events handover (fix-events12)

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
- fix-events12:
  - `RoadBradleys.RunEvent` (`event_roadbradley`). The scheduled run stays skipped: it needs
    `WipeTimer.serverinstance`, which no test map has.
  - `AvoidObstacles` (two Bradleys). Every hull takes its pinned pose before any step.
  - Scientists, Bradley side (`scientists.rs`, `deploy.rs`): deploy and recall coroutines,
    remount, `KillSpawnedScientists`, `SmokeGrenade.Explode` (`events/smoke_grenade.rs`).
    Brain half: `npc/brain/events_api.rs` plus a `Nav::mount_apc` hook in rsf-npc.
  - Native PhysX oracle `tools/unity-native/physx_oracle.c`, and `rsf-physics probe --cast/--batch`
    and `bench --capsules-far`. These proved our capsule sweep maths matches Unity bit for bit, so
    the pole gap is in the shape pose and the clip bounds (PHYSICS.md).

## World checks

| Check | Score |
|---|---|
| bradley | 2065/2065 |
| bradley guns | 429/429 |
| bradley road (new) | 875/880 |
| bradley crew (new, live brains) | 36/901 |
| airdrop, cargo, ch47 | unchanged (exact) |
| heli main / guns / strafe / flee | 1855/2660, 151/166, 170/314, 249/482 |

Notes on the two new checks:
- Road: the last 5 diffs are dumps 74–77. #2's trace misses #4's hull for two steps.
- Crew: the first deploy matches. After that, vanilla's scientists kill p1 and ours do not, so
  everything later diverges (BRADLEY.md § World checks). That is NPC combat, not the APC.

## Install at merge

- `out/truth-stage/events12/bradley.json` → `out/truth/26139947/bradley.json`.
  - It is the old file plus a `scientists` key; the rest is identical.
  - Without it, `CrewData` is empty and no scientists deploy.

## Next

1. Merge `npc::brain::overrides` (fix-npc4) and set it in `deploy::spawn_scientist`:
   - `set_virtual_info_zone(npc, bradley, zone)` from bradley.json `scientists.zone`. That zone
     holds 16 cover points and 30 move points, local to the hull. `SetMovePointTerrainYOnEnable`
     re-grounds the move points on each `AIRoot.SetActive(true)`.
   - `clear` when it is deactivated.
   - `set_spawn_override(movement_tick_start_delay: 0, road_spawned: true)`.
   - Then compare the crew check again.
2. Crew check: vanilla gets one extra coax shot right after the first hit (dump 12). Likely
   `AddOrUpdateTarget` ordering inside `OnAttacked`.
3. Cargo scientists: 14 `NPCSpawner`s per layout, each with its own `VirtualInfoZone`. They need
   the same overrides plus `TriggerParent` local space.
4. Road check, last 5 diffs: test the convex sweep against the oracle (add `sweepConvex*` offsets
   to physx_oracle.c).
5. Pole capsule: read the live PxShape through the truth mod (PHYSICS.md).
6. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`).
- Captures need `RSF_DET_RANDLOG=1`, and `RSF_DET_INVOKES=0-<frames>` when invoke order matters.
- `rsf.hit … Explosion` on the Bradley deals 35 % (its protection): 600 raw is 210.
- `tools/fixgate.sh` builds the working tree once it gets the build lock, which can be many
  minutes after you start it. Don't edit crates while it waits.
- A body with interpolation (Bradley): `Update` sees the interpolated pose (BRADLEY.md § Pins).
