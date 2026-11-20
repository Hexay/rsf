# Port harness: turret setters, sentry recapture (harness6, 2026-11-20)

Branch `fix-harness6` from origin/fix-harness5 (41b0a94d). Base: research/harness5-handover.md,
PROBES.md § Vectors. Baseline (local, `REMOTE_SLOTS=0`): `591 pass, 109 known, 242 skip, 0 fail`.

## Recapture (done)

The checked-in sentry-target / turret-target probes predate harness5's auto-property fix: no
`<nextShotTime>k__BackingField` (TargetTick's shot gate), `lastShotTime`, `peekIndex`, `ViewerCount`.
- Packets: `rsre packet 26139947 <19 turret fns> --repo out/harness6/prepo` (rsre needs
  `DOTNET_ROLL_FORWARD=Major`: only .NET 10 runtime on the box).
- Tomls: `replay probes-gen --vectors <sys> --fns … --packets out/harness6/prepo/out/packets/26139947`
  → data/vector-probes/server/{sentry-target,turret-target}.toml.
- Captures: scratchpad `harness6/cap.sh <sys> <run> <frames>` (clone 26139947-harness6, PORT 29860,
  TAP_BIN out/tap-bin/harness6): sentry-target 700 frames (115 vectors), cap-turret-target 964 (92).
  Installed into data/vectors/server/{sentry-target,turret-target}/ (seq ids changed: re-key known.txt
  IsValid #6231.. entries). Kill vectors in the new data: TargetTick/RunScheduledTick/SetTarget/
  TargetScan 2 each (sentry), ScanQueue/Tick RunJob 1 each (turret-target).

## Setters (done, uncommitted until the run reports)

- autoturret/vector_fields.rs: `part_fields!(Brain)` for every Brain field by vanilla name (incl.
  backing fields), `peekIndex`, `targetVisible`/`authDirty` (rsf-io node or brain), read-only
  `aimCone`, `sightRange`, `rotateMode` (bandit Merged 1, scientist Separate 0), `useSleeperHostile`.
  Brain gained `gun_yaw_ls` (`gunAimYawRotLS`, stored only) and `last_shot` (`lastShotTime`, set in tick.rs).
- io/turret_vector.rs: `ensureOutputsUpdated`, `lastPassthroughEnergy` (sentry: no node, defaults).
- watch/player.rs: `unHostileTime` (non-player, realtime↔sim via RealTimeSkew), `sleepStartTime`,
  NPC `lastTickTime` (0). watch/weapon.rs: `repeatDelay`, BaseProjectile consts, `nextAttackTime`.
- vector/part.rs: `Leaf` for f64, u32.

## Open / next

- Sentry gun pose: ours' `clocks::sentry::geom` assumes the gun converged on `aimDir`; vanilla's
  `GetCenterMuzzle` uses `gunAimYawRotLS`/`gunAimPitchOrTotalRotLS` (Separate on the scientist rig).
  If FireGun/TargetTick fail on muzzle/aim ulps: port Separate `UpdateAiming` + matrix centre muzzle
  (needs the prefab's initial yaw/pitch rotations; npc/navbuild/matrix.rs has TRS).
- Duplicate port tags in clocks/sentry (TargetTick, SetTarget, TargetScan, ObjectVisible, HasTarget,
  UpdateFacingToTarget, OnAttacked): one invoker per tag wins; mark the replay stand-ins
  `vector = skip("replay stand-in …")` if they shadow autoturret's.
- Still skip by design: IsAuthed (`arg id not recorded`), ServerInit_Interference (`Vis.colCount`).
- Clone /srv/agents/work/rust-builds/26139947-harness6 still present: remove when no recapture is needed.

## Also done

- clocks::sentry's replay stand-ins (TargetTick, TargetScan, SetTarget, ObjectVisible) are
  `vector = skip(…)`: their invokers shadowed autoturret's (same tag, `signature: rig`).
- No `nextAttackTime` reader: the probe records it null on held weapons (ours' −∞ failed "kept null").
- `unHostileTime` reads only `BaseCombatEntity`s (held weapons have none).

## Results (out/harness6/t3.log, `RSF_VECTORS_ALL=1`)

Whole suite: `617 pass, 103 known, 173 skip, 68 fail` → the 68 (all turret captures) went into
known.txt as T1–T9 (legend there). Turret captures (sentry-target + cap-turret-target + turrets):
skips before 122 (harness5 all1.log) → now running; fails triaged: T1 15, T2 11 (tap limits),
T3 6, T4 9, T5 10, T6 8, T7 4, T8 2, T9 2, map sentry 1 (open divergences).

Kill vectors (scratchpad kills list; `"destroyed":true` in the new data):
- RunScheduledTick sentry-target#111885, #122523: run, fail T6 (ours' scarecrow post save: heldEntity,
  belt UID — the kill/drop path differs). UpdateAutoTurretTick.RunJob #137117: T4. ScanQueue #138133: T5.
- TargetTick #111892/#122530, TargetScan #112746/#123456, SetTarget #112748/#123458: still Skip
  "signature: b": the auto invoker can't hand a `&mut Brain` part. Next: hand invokers in
  autoturret/vector.rs (`with_brain` + `tick::target_tick` / `scan::target_scan` / `scan::set_target`,
  arg `newTarget`), like `idle_tick`. FireGun (8) skips `signature: rig` (sentry fire_gun takes the
  rig + misses): a hand invoker from the Brain.

## Next (priority)

1. Hand invokers above (unlocks TargetTick 15, TargetScan 24, SetTarget 4, FireGun 8).
2. T6 kill path (scarecrow held item / belt after death), T4 ammo count, T5 timers: real
   divergences, run `RSF_VECTORS=<fn> RSF_VECTORS_ALL=1` and read the first differing leaf.
3. T1/T2: tap side (record IsValid ent for static extension calls; inlined getters) or a
   `Port::ignored`-style callee filter.
4. Remove clone /srv/agents/work/rust-builds/26139947-harness6 when no recapture is pending.

Gate at 686c7d87: vectors `617 pass, 171 known, 173 skip, 0 fail` plain and `RSF_VECTORS_SHUFFLE=7`
(out/harness6/t4*.log); clippy 13-package set clean; porttags lint 0 missing; `--test server` 590
pass. fix-harness5 not on master at push: merge origin/master once it lands. Clone removed.

Live code touched: autoturret Brain (`last_shot`, `gun_yaw_ls` stored only), `vector = skip` attrs.
No regress run yet (behaviour unchanged except the new write-only `last_shot`).
