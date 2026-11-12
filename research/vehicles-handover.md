# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles10` (from fix-vehicles9: it was not on origin/master yet), worktree
/srv/agents/work/rf-veh10. Status and design: docs/server/VEHICLES.md § Engines and fuel,
§ Terrain, § Trains, § World check, § Collision damage. Method list: `task rsre -- packet vehicles`.

## Done (fix-vehicles10)

- Train sync vars sent (`store_syncs`: fuel/cars packed via WarmupSyncVars, lined-up at once).
- Torpedo firing point from truth (`TorpedoFiringPoint`, VehicleDump) + `GetWithInaccuracy` turn
  on the server stream (`fire_projectile::torpedo_inaccuracy`). `task sub:world` 3137/3137.
- `CheckInvalidBoat`/`BoatActualDeath` in the late invoke phase (decompile: LateUpdate is DoTick's
  only caller); DoRemoves heartbeat moved before the scenario step (`removes::heartbeat_slot`).
- World check: Reserved7 for every family (engine on or off), heli wheel sleep, terrain check +
  snowmobile slow mode (truth terrain.json, `WorldDataDump.Terrain`), heli `lastEngineOnTime` from
  realtime. `task vehicles:world` 18701 → 21932/25208; `--lib` so it exits 0.

## Open

- vehicles world check left (3276 lines, all minicopter): see VEHICLES.md § World check — next
  step is `PlayerHelicopter.UpdateNetwork` as a lockstep invoke + a recapture with
  `RSF_DET_INVOKES` (fixes most `lastEngineOnTime` lines); h2's fall and wheel contacts are physics.
- Goal 3 (not started): pedal bike `HumanFuelSystem` (TryUseFuel quirk `pendingFuel += seconds +
  fuelUsedPerSecond`), DPV engine/fuel/input (`UpdateMovementState` R6, burn Lerp(idle,max,|throttle|),
  `MeetsEngineRequirements` = AnyMounted, LightToggle R5), HotAirBalloon completion, Tugboat (runs
  as `Kind::Rowboat`: its SetFuelAmount/lights/decay overrides missing), AttackHelicopter, horses,
  PlayerBoat, Kayak, MLRS, siege engines. Recon: out/packets/26139947/vehicles.{md,json}.

## Probe recipe (short det capture, own clone)

`RSF_SCENARIO=$PWD/data/scenarios/vehicles.txt FRAMES=100 OUT=out/veh7/probe1 PORT=29740
SERVER_DIR=…/26139947-<area> TAP_BIN=out/tap-bin/veh9 PROBES=<toml> RSF_DET_RANDLOG=1
RSF_DET_INVOKES=0-100 tools/locked.sh vanilla sh tools/determinism-run.sh` (~3 min). Gotchas: a
short run's server.log is cut (Unity buffers it), use probe.jsonl; `RSF_SCENARIO` is required
(vectors-run.sh sets it, determinism-run.sh does not). Probe `like` does not copy `watch`; leaf
probes `cap = 0`; ported fns must be `traced`. A vector lists only top-level callees: a leaf nested
in a probed callee is never recorded (the oracle needs a graph fallback). A vector's `post` holds
only changed fields (fall back to `pre`). Flags: `Reserved5` = 0x800 (0x2000 is `Busy`). A family's
fuel vectors carry its probe set: don't append them to another capture's EntityFuelSystem files.
Two captures can't share one server clone at once (the second fails in 1 s). A truth run on a
private clone: stage the output, `RSF_REGRESS_TRUTH=<staged> FULL=1 tools/fixgate.sh`, then
install with the old file as `.prev`.
