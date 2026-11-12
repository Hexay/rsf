# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles13` (origin/master merged), worktree /srv/agents/work/rf-veh13. Status and
design: docs/server/VEHICLES.md § Engines and fuel, § World check. Method list:
`task rsre -- packet vehicles`.

## Done (fix-vehicles13)

- vehicles3 captured (out/vectors/vehicles3, tap `out/tap-bin/veh13`). The first capture showed
  vanilla's `AttemptMount` put pl1 on the gunner seat (nearest the eyes), so the engine never
  started: players swapped, rockets and flares added (`rsf.tag rk AttackHelicopterRockets`,
  `rsf.give rk …`); dumps add ` a=GetRocketAmount:rocketsSinceReload:HasFlareAmmo`.
  `task vehicles3:world`: **632/637**. Other world checks unchanged: vehicles 24865/25208,
  vehicles2 4611/4611, boats 6674/6674, submarine 3137/3137, trains 1937/1937. Gate (selective,
  ran all 165 regress entries) green at 1e522400, no Regress-Accept needed.
- The attack heli has no wheels (truth `wheels: []`): never `IsGrounded`, no wheel flags
  (`VehicleFields::wheel_flags`).
- Attack heli pod ported (`engine/rockets.rs`): rockets, flares, ammo type / reload RPCs; muzzle,
  flare and turret poses added to components.json (tools/truth `VehicleDump` `AttackHeli*`;
  installed 2026-11-12, additive, old file `components.json.prev`).
- `DiverPropulsionVehicle.SendClientFuelInfo` vector-checked (probe/oracle carry the tank's
  `maxStackSize`; DPV files recaptured from out/vectors/vehicles2-vec13).
- HotAirBalloon `EngineSwitch` / `ScheduleOff` (unit-tested: the tap cannot send RPCs).

## Open

- vehicles3 diffs left (5): ah throttle f64–65 (ours 0, vanilla −1 before anyone mounts); rocket
  damage at f362 and f378 and the death at f394 land one frame early on ours — check the
  projectile's flight/`DelayedImpactDamage` timing against vanilla's ServerProjectile.
- Attack heli turret (`AttackHelicopterTurret`): `RefreshGunState` (InvokeRandomized 0/0.25/0.05:
  a jitter draw per turret), gunner aim (`ClampEyeAngle`, `RPCRotation`), `TryFireWeapon` (held
  entity `ServerUse`), the gunner's rockets; the pod's `OnItemAddedOrRemoved`. A scenario for the
  gunner view needs a tap command that sends an RPC (or `SetFlag Reserved9`).
- Left in vehicles world check: physics only (h2's fall, h1's resting tilt) — VEHICLES.md.
- Not started: horses, PlayerBoat, Kayak (mostly physics + a drag `TimeCachedValue` draw; its
  `ServerInit` draw), MLRS, siege engines; balloon `UpdateIsGrounded`/equipment (recon:
  out/packets/26139947/vehicles.{md,json}, generated before most ports — regenerate).

## Probe recipe (short det capture, own clone)

See git show a470e268:research/vehicles-handover.md § Probe recipe. vectors-run.sh copies
26139947 to `SERVER_DIR` (reflink); delete the clone after. Pass `OUT=` to vectors-run.sh: its
default `out/vectors/$SYSTEM` is the world check's capture. A components-only truth run:
`SERVER_DIR=<clone> DEST=out/truth-stage/x RSF_TRUTH_ONLY=components tools/truth-run.sh` (~3
min; a C# build error still deploys the previous DLL — check the build line).
