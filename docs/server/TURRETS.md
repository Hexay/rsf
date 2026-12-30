# Turrets

`clocks/turret.rs`: every `AutoTurret`'s idle sweep (`IdleTick`) and `SendAimDir`, on vanilla's
recorded ticks (`rsf.pins` `clock_ticks`, docs/server/PERSISTENCE.md). `clocks/sentry/`: the
`NPCAutoTurret` sentries (bandit camp, outpost, barge) also target and fire. Replays only. Live
(no recorded ticks), every turret, sentries included, runs the `autoturret/` brain (§ Live
sentries). A replay's idle aim is exact only on `turret` records (docs/net/TAP-CLOCKS.md): a capture
without them holds neither the ticks' `dt` nor the retargets' draws, so its `CLIENT_ReceiveAimDir` can't match.

## Sentry targeting (`clocks/sentry/`)

- `TargetScan` every frame: lose the target (dead, unseen and undamaged 3 s, out of
  `sightRange`, not hostile), then scan the `TargetTrigger` contents (colliders on AI or
  Player (Server) within `sightRange`) when a player or NPC entered or 1 s of real time (`sentry.scantimer`) passed.
  Both run on vanilla's recorded frames and fixed steps, from a spawn's next step on (`scan_clock`).
  A capture that recorded the trigger's entries and exits (tools/tap `TurretTriggerTap.cs`) replaces ours' colliders (`trigger`):
  a replayed NPC moves only by its sends, about every 0.1 s, so by its collider it would enter late.
  Hostile = `IsHostile` (`combat::state::is_hostile`, incl. the pinned `hostile_before`),
  scarecrows and non-scientist NPC players, or a sleeper asleep ≥ 1200 s (sleep start = first
  frame seen asleep: vanilla's `sleepStartTime` is not saved).
- `ObjectVisible`: eye `CheckSphere`, then up to three `TraceAll` rays (`visibilityOffsets`) over
  rsf-physics; other players and twig blocks/ladders don't block.
- `SetTarget` runs `targetacquired`/`targetlost` at the root; `OnAttacked` retargets the
  attacker (`melee::on_attacked` → `sentry::on_attacked`).
- `TargetTick` on the 0.2 s `RunScheduledTick` grid: phase from the last recorded idle tick
  (the tap records no target ticks); a recorded idle tick while ours has a target runs
  `TargetTick` instead. `FireGun` from the centre muzzle along the gun, not `aimDir`:
  `UpdateAiming` (`geom::update_aiming`, every `ServerDo`, here every frame) lerps it at speed
  35 (15 idle) only while Unity's quaternion `!=` holds (dot ≤ 1 − 1e-6, ~0.16°), so it rests
  short of `aimDir` by a history-dependent residual that flips hits (turret-hostile-s7: vanilla's
  gun x 0.11306 / 0.11501 / 0.11478 on one fixed target). Det frames make the residual
  vanilla's; wall-clock entries keep a different one. 300 m `TraceAll`, damage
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

## Player turrets: brain (`autoturret/`)

- Schedule: `ServerInit`'s three invokes (lockstep: the shared `InvokeHandler`, else ours' own
  dues) feed `ServerMgr.Update`'s queues (scan list, ammo, tick); `RunScheduledTick` → offline
  aim up / `TargetTick` / `IdleTick` (two draws on the shared stream). NPC sentries get the same
  brain (§ Live sentries). Replays keep vanilla's
  recorded ticks and pins (`clocks::turret`): the turret draws on the global stream.
- Replays (`replay.rs`): player turrets get the brain without invokes. The tap records
  `IdleTick` only, so ours runs `OfflineTick` (aim up) every frame while offline, `ServerDo`
  every frame, `TargetTick` on the 0.2 s grid from the last recorded tick (a recorded idle tick
  while ours targets runs `TargetTick`), `TargetScan` from the scan list, its trigger from vanilla's
  recorded entries when the capture has them (`clocks::sentry::trigger`); the clocks' aim (save,
  `SendAimDir`) follows the brain. Gotcha: `TargetScan` waits while `aimDir == up`, so a turret
  acquires only after its first idle tick past `SetOnline` (turret-power probes).
- Targeting (`scan.rs`): trigger contents within `sightRange`, hostility/auth/peacekeeper rules,
  `ObjectVisible` with the peek offsets, `OnAttacked` retarget; `SetTarget`'s IO half is rsf-io's.
- Weapon (`weapon.rs`, `fire.rs`): slot 0's gun attached 0.5 s after an inventory change,
  `CanAcceptItem` (`Accept::Turret`), reload from the inventory (the magazine unloads first),
  `totalAmmo` onto the IO outputs, bursts, `FireAttachedGun` → `ServerUse` traces through the
  shared `npc::shots::process_hit`.
- World check: `data/scenarios/turret-gun.txt` (`SYSTEM=turret-gun`, command as above);
  `RSF_IO_WORLD=$PWD/out/vectors/turret-gun/server.log task io:world` compares each turret's
  target, `totalAmmo` and magazine exactly, aim in ulps (UnityPlayer's native sin/cos in `Euler`
  and `AngleAxis` aren't libm's: a few ulps). The `rsf-tap turret` dump line has it all.
- Targets: `data/scenarios/turret-target.txt` (`SYSTEM=turret-target`, probes
  `data/vector-probes/turret-target.toml`: call records to read beside ours, the fns trace
  physics so no rsf-io vectors) — a scarecrow shot dead, peacekeeper vs scientist then scarecrow,
  an authed scientist, one out of range, one behind a stone wall. The check adds the NPCs' health
  (damage dealt) and death; lanes need the flat shore at z 90..125 (elsewhere map statics sit at
  the eye). Same-frame turret ticks draw in vanilla's `curList` order: the check runs ours' due
  invokes in det-invokes.txt's order (`census::InvokeOrder`).
- Guns (`spin.rs`, `fire.rs`): `ITurretNotify` → `SpinUpWeapon` warmup (`CanShoot` = fully
  spun), hits whose flight is over 0.2 s land later (`DelayedHits`), gravity ammo's water factor.
  Check: `data/scenarios/turret-weapons.txt` (minigun, hunting bow, crossbow vs scarecrows;
  probes `data/vector-probes/turret-weapons.toml`). An NPC's `baseProtection` is its clothing's.

## Live sentries (`autoturret/`, `!Brain::player`)

- `NPCAutoTurret`'s overrides on the shared brain: no interference (`ShouldApplyInterference`),
  `Ignore` (scientists, bandit guards), its `IsEntityHostile` (shopkeepers never; sleepers after
  `sleeperhostiledelay` of `secondsSleeping`, `entity::sleep_time`), `InFiringArc` always, the rig
  and `sightRange` from `clocks::sentry::geom`, and `TargetTick`'s fallback weapon
  (`clocks::sentry::fire::fire_gun`, 15° engagement, 0.115 s refire). No IO node: `targetVisible`
  and `authDirty` live on the brain, `SetTarget` plays the effects itself.
- `TargetScan` admits the `TargetTrigger` contents through `plugins::trigger_hooks` (OnEntityEnter)
  every frame, so vendors and NPCs walking into a sentry's trigger reach plugins live.
- Check: `data/scenarios/sentry-target.txt` (capture line in it), `RSF_IO_WORLD=$PWD/out/vectors/
  sentry-target/server.log task io:world`: 32/32 over 7 dumps. The check dumps a sentry's IO line
  without an rsf-io node (energy 0). Ours still draws `AutoTurret.TargetTick` / aim cone keys at
  f121/f129 that vanilla's census lacks (NPC fire sites: unmatched, outcomes equal).
- `IsBeingControlled` (`ViewerCount`, `ControllingViewerId`) is ported; turret remote control
  (`InitializeControl`/`StopControl`) is not, so it stays false.

## Not ported

Player turrets: remote control, instruments, train targets, the muzzle-aligned weapon pose.
`GunTrap` (~200 lines): its `TargetTrigger` is a scaled convex mesh collider, not in our physics.
Rocket ammo is unreachable: every launcher has `usableByTurret` false.
Scenario NPCs run NPCPlayer.ServerInit (`spawn_group::npc_server_init`: loadout from
spawngroups.json `npcs`, `RSF_IO_SPAWNGROUPS` in the check) and the check loads the combat data
(bone areas, armor), so the crossbow scarecrow's 2.5 % Arrow protection holds (turret-weapons 48/48).
Sleepers and incapacitated players lie down (`entity::colliders::PlayerShape`, the forced
`RefreshColliderSize` sites), so shots aimed at a sleeper's +0.1 m mostly miss and
`forceDamageBlockedSleepers` does the damage, as in vanilla (turret-flap-s12). Connected
players refresh every 0.25 ± 0.05 s: ducked or swimming, the capsule is 1.5 m.
