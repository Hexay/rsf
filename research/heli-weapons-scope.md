# Patrol heli: targets, guns, strafe, flee (scoping, 2026-11-11)

What's left of the patrol heli after fix-events2/3 (docs/server/HELI.md). Vanilla:
`PatrolHelicopterAI.cs` (2060 lines), `HelicopterTurret.cs` (167), `PatrolHelicopter.cs`
(out/decomp/26139947; read-only).

## Status (2026-11-12, fix-events6)

Pieces 1–2 are ported (`targets.rs`, `guns.rs`; HELI.md § Ported) and checked by the guns world
check. 3–6 are next; state in research/heli-handover.md.

## Order in `Update` (ours: `events/heli/frame.rs::tick`)

`UpdateTargetList` → MoveToDestination → UpdateRotation → UpdateSpotlight → animation → AIThink
→ `DoMachineGuns` → restricted-patrol reset → retire check.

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

- data/scenarios/patrolheli-guns.txt: a `player.prefab` bot with an AK (threat 2) at (130, 60),
  the heli sent there by `SetInitialDestination`. Scarecrows/scientists don't work:
  `WasAttacked` skips ScientistNPC, and `AddNewTargetsToList` needs threat level > 0.5.
- Strafe needs a target lost for 6 s while a gun holds it (`UpdateTargetList`'s roll); flee
  needs a BasePlayer initiator on the heli's damage (`rsf.call h1 Hurt` has none, so
  `OtherDamaged`/`WeakspotDamaged` return early).

## Order of work

Targets + guns (done), then strafe/rockets, then flee/zones, then weakspots/save. Each step
gets the world check at its own scenario, `FULL=1 tools/fixgate.sh` and a push.
