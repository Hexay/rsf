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

## Not ported

Player-deployed `AutoTurret` targeting (power, auth list, attached weapon `ServerUse`, ammo,
interference), remote control, the turret's own `ServerThink` schedule in live play.
Sleepers and incapacitated players lie down (`entity::colliders::PlayerShape`, the forced
`RefreshColliderSize` sites), so shots aimed at a sleeper's +0.1 m mostly miss and
`forceDamageBlockedSleepers` does the damage, as in vanilla (turret-flap-s12). Not ported: the
ducked/swimming collider and the 0.25 s unforced refresh of connected players.
