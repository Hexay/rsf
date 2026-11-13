# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles14` (origin/master merged), worktree /srv/agents/work/rf-veh14. Status and
design: docs/server/VEHICLES.md § Engines and fuel (AttackHelicopter), § World check. Method
list: `task rsre -- packet vehicles`.

## Done (fix-vehicles14)

- Projectiles step in the FixedUpdate slot (`weapons::fixed_step`, before Update): vehicles3's
  rocket hits and heli death were one frame late on ours (not early). vehicles3 **635/637**.
- `AttackHelicopterTurret` ported (`engine/turret.rs`, `turret_aim.rs`): gun state invoke (its
  jitter on the shared stream), `UpdateAttachedWeapon` as a lockstep one-shot invoke, ammo
  amounts, gunner aim/`RPCRotation`, `TryFireWeapon`, reload; the gunner's rockets
  (`PassengerInput`); the pod's `OnItemAddedOrRemoved` (`ResetFiringTimes`).
- vehicles4 captured (data/scenarios/vehicles4.txt, out/vectors/vehicles4, tap
  `out/tap-bin/veh14`): tap `rsf.input` takes `pitch,yaw` aim angles, the heli dump appends
  ` g=GunState:clip:inventory:lastSentX:lastSentY:GunX:GunY`; the gunner view opens through
  `rsf.call ah RPC_OpenGunnerView pl2`. `task vehicles4:world`: **594/637**.
- Census: an untagged child of a tagged spawn takes vanilla's id at the same offset
  (`census::census_key`), and `rsf.tag` replies join `VanillaIds` — without it the turret's
  jitter draws missed from f40 on.
- Other world checks unchanged: vehicles 24865/25208, vehicles2 4611/4611, boats 6674/6674,
  submarine 3137/3137, trains 1937/1937.
- Gate: plain `tools/fixgate.sh` on the merge (8b612bad); result in out/gate/rf-veh14-20261112-222135/.

## Open

- vehicles3/4 left: the riderless throttle (`SetDefaultInputState`: ours not `IsGrounded` at
  f64–65 and after both riders leave, f660–700 in vehicles4; vanilla grounded → throttle 0).
  Physics (the body's resting contact) unless the cached-grounded path is wrong; check
  `heli::is_grounded`'s `Reserved7` cache vs vanilla's `cacheGrounded` first.
- Turret: g= angles not compared (they follow the resting body); `muzzleYOffset` (no gun muzzle
  in truth: add it to tools/truth `VehicleDump`), `WarmupTick`, safe zone.
- Not started: horses, PlayerBoat, Kayak (mostly physics + a drag `TimeCachedValue` draw; its
  `ServerInit` draw), MLRS, siege engines; balloon `UpdateIsGrounded`/equipment (recon:
  out/packets/26139947/vehicles.{md,json}, generated before most ports — regenerate).

## Probe recipe (short det capture, own clone)

See git show a470e268:research/vehicles-handover.md § Probe recipe. vectors-run.sh copies
26139947 to `SERVER_DIR` (reflink); delete the clone after. Pass `OUT=` to vectors-run.sh: its
default `out/vectors/$SYSTEM` is the world check's capture. A components-only truth run:
`SERVER_DIR=<clone> DEST=out/truth-stage/x RSF_TRUTH_ONLY=components tools/truth-run.sh` (~3
min; a C# build error still deploys the previous DLL — check the build line).
