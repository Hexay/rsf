# Turrets

`clocks/turret.rs`: every `AutoTurret`'s idle sweep (`IdleTick`) and `SendAimDir`, on vanilla's
recorded ticks (`rsf.pins` `clock_ticks`, docs/server/PERSISTENCE.md). `clocks/sentry/`: the
`NPCAutoTurret` sentries (bandit camp, outpost, barge) also target and fire. Replays only: live
play has no recorded ticks, so turrets keep their loaded aim.

## Sentry targeting (`clocks/sentry/`)

- `TargetScan` every frame: lose the target (dead, unseen and undamaged 3 s, out of
  `sightRange`, not hostile), then scan the `TargetTrigger` contents (colliders on AI or
  Player (Server) within `sightRange`) when a player entered or 1 s (`sentry.scantimer`) passed.
  Hostile = `IsHostile` (`combat::state::is_hostile`, incl. the pinned `hostile_before`),
  scarecrows and non-scientist NPC players, or a sleeper asleep ≥ 1200 s (sleep start = first
  frame seen asleep: vanilla's `sleepStartTime` is not saved).
- `ObjectVisible`: eye `CheckSphere`, then up to three `TraceAll` rays (`visibilityOffsets`) over
  rsf-physics; other players and twig blocks/ladders don't block.
- `SetTarget` runs `targetacquired`/`targetlost` at the root; `OnAttacked` retargets the
  attacker (`melee::on_attacked` → `sentry::on_attacked`).
- `TargetTick` on the 0.2 s `RunScheduledTick` grid: phase from the last recorded idle tick
  (the tap records no target ticks); a recorded idle tick while ours has a target runs
  `TargetTick` instead. `FireGun` from the centre muzzle with the gun converged on `aimDir`
  (`UpdateAiming` at speed 35 over a ≥ 0.03 s step reaches its goal), 300 m `TraceAll`, damage
  `15 × Random.Range(0.9, 1.1)` (halved for a non-target player), forced damage after 2 misses,
  `Hurt(5)` on a blocked sleeping target, `CLIENT_FireGun(muzzle name, end point)`.
- Draws: the aim cone is pinned (`AimConeUtil.GetModifiedAimConeDirection` in the capture's
  `rand.jsonl`); `ApplyDamage` continues vanilla's stream after it (`rand::range_after_recorded`).
- Rig (pivot, centre muzzle, eyes, sight range, muzzle name) per prefab in `geom.rs`, read off
  the bundles with `rsf-assets-scan --prefab <path> --fields 3000` (Transforms print local TRS).

## Player turrets: power and auth

- Power (`rsf-io` `turret`, an IO node like any ported class): `IOStateChanged` →
  `InitiateStartup` (online sound, `SetOnline` 2 s later) / `InitiateShutdown`, `SetIsOnline`
  (On, `SetTarget(null)`), output slots (target / ammo ≤ 50 / no ammo), peacekeeper mode
  (Reserved1), interference (OnFire) between turrets within 40 m (`PowerOrder`, overload at
  `sentry.maxinterference` 12). Vector-checked (`data/vector-probes/electricity.toml` +
  `data/scenarios/turrets.txt`: `SYSTEM=turrets PROBES=data/vector-probes/electricity.toml
  VEC_OUT=out/vectors/turrets-vec RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-1000 FRAMES=1000
  tools/locked.sh vanilla sh tools/vectors-run.sh`, copy `AutoTurret.*.jsonl` into data/vectors);
  world check `RSF_IO_WORLD=$PWD/out/vectors/turrets/server.log task io:world`.
- Host (`io/turret.rs`, `deployable/electric/turret.rs`): effects by prefab field, nearby turrets
  by position (spawned deployables have no `Vis.Entities` colliders), the authorized list
  (`TurretAuth`; Save to disk and authed viewers, Load), RPCs AddSelfAuthorize (+ OnDeployed),
  RemoveSelfAuthorize, ClearList, AssignToFriend, FlipAim, SERVER_Peacekeeper/AttackAll.

## Not ported

Player-deployed `AutoTurret` targeting and firing (`has_target` stays false), the attached
weapon, ammo (`totalAmmo` stays 0), remote control, the turret's own `ServerThink`/`ServerDo`/
`SendAimDir` schedule in live play (idle sweep: replay pins only).
Sleepers and incapacitated players lie down (`entity::colliders::PlayerShape`, the forced
`RefreshColliderSize` sites), so shots aimed at a sleeper's +0.1 m mostly miss and
`forceDamageBlockedSleepers` does the damage, as in vanilla (turret-flap-s12). Not ported: the
ducked/swimming collider and the 0.25 s unforced refresh of connected players.
