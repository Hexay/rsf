# Patrol heli: targets, guns, strafe, flee (scoping, 2026-11-11)

What's left of the patrol heli after fix-events2/3 (docs/server/HELI.md). Vanilla:
`PatrolHelicopterAI.cs` (2060 lines), `HelicopterTurret.cs` (167), `PatrolHelicopter.cs`
(out/decomp/26139947; read-only).

## Open: dump 37 (before any of the below)

The world check (`out/heli/cap3`) is 1811/2660 identical, and it first diverges at dump 37
(f1185, h2 `pushVec.y` a few ulps off). Terrain sphere sweeps are now PhysX-exact (fix-events3,
`hf-sweep-check`). From f1120, h2's TerrainPushback casts hit **World (layer 16) meshes**, e.g.
the rocks near (-85, 47, -108), as well as the terrain.

- Suspect: the scaled-mesh sweep path (`mesh/sweep_scaled.rs`, checked against only 4 guns'
  probes) or the baked static pose/scale of those rocks.
- Next step: probe `UnityEngine.Physics.SphereCast` returns in vanilla (or replay these exact
  casts through the rsf-physx scene with the vanilla scene dump) and compare per cast.
- Debug aid: a `tracing::debug!` of each hit (layer, triangle) in `heli/flight.rs::sphere_cast`,
  run with `RUST_LOG=rsf_server::events::heli=debug`.

## Order in `Update` (ours: `events/heli/frame.rs::tick`)

`UpdateTargetList` → MoveToDestination → UpdateRotation → UpdateSpotlight → animation → AIThink
→ `DoMachineGuns` → restricted-patrol reset → retire check. Ours lacks the first and the
`DoMachineGuns` step. Both are no-ops with no players nearby, which is why the current scenario
(no players) matches without them.

## Pieces

1. **Targets** (`UpdateTargetList`, `AddNewTargetsToList`, `PlayerVisible`, `WasAttacked`).
   - `GetPlayersInSphere(pos, 150)`; keep players with threat level > 0.5 that are visible.
   - Visibility = `GamePhysics.Trace` from 6 m below the heli toward the eyes, mask 1218652417,
     and the hit must be the player itself.
   - A line-of-sight check every 1 s; a target is dropped after 6 s unseen.
   - Draws: `Random.Range(0,1)` (×2 sites).
   - Needs: player hit colliders on the trace (rsf-physics dynamic set), threat level
     (BasePlayer.GetThreatLevel: held weapon), safe zone, night check (TOD).
2. **Door guns** (`HelicopterTurret`).
   - `UpdateTargetFromList`: `Random.Range(0,n)`.
   - `UpdateTargetVisibility`: trace from the muzzle; the muzzle chain is in heli.json and rotates
     with the rotor pivot.
   - `TurretThink` runs bursts on `Time.time` (`burstLength`, `fireRate` 0.09, 4 s between bursts).
   - `PatrolHelicopterAI.FireGun`: an aim cone from `bulletAccuracy`, hit trace, damage scaled by
     `bulletDamageScale`; read it for its draws.
   - Dump tokens exist (L./R. `_target`, `lastBurstTime`, …: `dump.rs` prints vanilla's initial values).
3. **Strafe / rockets / napalm** (`State_Strafe_Enter/Think`, `FireRocket`, `CanStrafe` /
   `CanUseNapalm`: their `Random.Range(15,25)` / `(25,35)` draw on every call).
   - Rocket count: `12 + Range(-3,16)` or `12 + Range(-1,1)`.
   - `FireRocket`: `Range(3.9,4.1)` spread, a projectile from the tube chains.
   - Rockets are `ServerProjectile` entities: check whether `weapons/` already ports them.
4. **Flee / danger and no-go zones** (`UpdateDangerZones`, `State_Flee_Enter`: `insideUnitCircle`,
   `FindValidDestination`'s 5 tries against no-go zones). These are fed only by player damage
   (`WeakspotDamaged`, `OtherDamaged`), so they need an attacker in the scenario.
5. **Weakspots**: `PatrolHelicopter.Hurt` with `info.HitBone` in a weakspot's bones →
   `weakspot.Hurt`. A tail rotor kill makes the heli critical. There are `damagedParticles`
   effects draws (`Range(0, bonenames)`) at 50 % and at 0 health.
6. **Save** `helicopter` msg (weakspot health, spotlight vector), map marker, `DoFlare` on a
   `RadarLock` (`Range(0.5,1)`).

## Scenario

- Add a player-type target the heli will shoot. A scarecrow/scientist won't do:
  `WasAttacked` skips ScientistNPC, and `AddNewTargetsToList` needs threat level > 0.5.
- The most likely fit is `rsf.spawn` of a BasePlayer bot holding a rifle, in the open near h1's
  first orbit, with `ai.think false`. Probe it on vanilla first.
- Dump the target's health each step. Add its L./R. gun fields and `_targetList`
  (ScenarioHeli.cs already prints them).
- Capture as in HELI.md § Checks (keep server.log, det-rand.jsonl, probe.jsonl; delete the rest).

## Order of work

Targets + guns (one capture), then strafe/rockets, then flee/zones, then weakspots/save. Each step
gets the world check at its own scenario, `FULL=1 tools/fixgate.sh` and a push.
