# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles8` (fix-vehicles7 + origin/master), worktree /srv/agents/work/rf-veh8.
Status and design: docs/server/VEHICLES.md § Engines and fuel, § World check, § Collision damage,
§ Car and balloon decay. Method list: `task rsre -- packet vehicles`.

## Done (fix-vehicles8)

- Boats in replays: the lockstep-only gate is gone. The 5 entries that lost an `update(target)`
  (sja3-npcshots-s25 #47 & co.) came from `MotorRowboat.SetFlags` going out as a snapshot; it is a
  `SendNetworkUpdate_Flags` scope (`Env::set_flags_only`). `RPC_EngineToggle`, `PostServerLoad` +
  `CheckInvalidBoat` / `ActualDeath` (`vehicle/boat_load.rs`), `Reserved7/8/9`.
- Boat vectors (data/vector-probes/boats.toml) + world check `task boats:world` 6674/6674.
- Submarine (`rsf-vehicle` `sub.rs`): input, oxygen, engine requirements, fuel burn, lights /
  torpedo flags, live `SubmarineUpdate`. Vectors (submarine.toml, 31 kept) + `task sub:world`
  3136/3137 (left: FinishStartingEngine one dump early — the known scenario-vs-InvokeHandler order).

## Open

- Trains / workcart (~500 portable lines; not started). Engine side in TrainEngine.cs 322–570:
  `VehicleFixedUpdate` (CheckEngineState, burn `Lerp(idle, max, |GetThrottleFraction|)`, the
  `*Sync` fields, lights off when off and driverless), `PlayerServerInput` (start on a fresh
  FORWARD/BACKWARD while off, throttle steps with 0.55 s hold repeat via `Player.clientTickInterval`,
  `Reserved8` horn = FIRE_PRIMARY, track selection), `MeetsEngineRequirements` (driver or a
  throttle setting, `CompleteTrain.AnyPlayersOnTrain` else `vehicle.trainskeeprunning`),
  `ServerFlagsChanged` (`Reserved5` + `CheckForHazards` invoke on start, `Reserved6` off on stop).
  Needs: a map with rails for a scenario (m2's 1000 map may have none — check the `.map` rail paths
  or use `--world bigmap`), Env leaves for track speed and hazards (spline: physics-side), and
  `CompleteTrain` coupling for AnyPlayersOnTrain. TrainCar decay/coupling and
  TrainCarUnloadable are separate.
- Heli collision damage (`DelayedImpactDamage`): needs a ClockTap record of
  `pendingImpactDamage` (the impact sum is physics), then an `rsf.collide`-style pin like
  `car_damage`. The sub's world check pins its damage from dumped health drops instead
  (`sub_damage_steps`); the same trick would cover the heli in the world check, not in replays.
- Sub not ported: torpedo fire (`TryFireProjectile`, `TorpedoFired`/`TorpedoFireFailed` — the
  fail RPC needs the driver's id in `Env`), `LightToggle`, `ProcessCollision`. In replays
  `Reserved7` never changes (no body), so a fresh sub runs the fixed step while vanilla's sleeps.
- World check left (vehicles): heli wheel flags + `SetDefaultInputState` roll/pitch
  (`IsGrounded`), FinishStartingEngine order, `Reserved7`/`Reserved8` physics flags.

## Probe recipe (short det capture, own clone)

`RSF_SCENARIO=$PWD/data/scenarios/vehicles.txt FRAMES=100 OUT=out/veh7/probe1 PORT=29740
SERVER_DIR=…/26139947-<area> TAP_BIN=out/tap-bin/veh PROBES=<toml> RSF_DET_RANDLOG=1
RSF_DET_INVOKES=0-100 tools/locked.sh vanilla sh tools/determinism-run.sh` (~3 min). Gotchas: a
short run's server.log is cut (Unity buffers it), use probe.jsonl; `RSF_SCENARIO` is required
(vectors-run.sh sets it, determinism-run.sh does not). Probe `like` does not copy `watch`; leaf
probes `cap = 0`; ported fns must be `traced`. A vector's `post` holds only changed fields (fall
back to `pre`). Flags: `Reserved5` = 0x800 (0x2000 is `Busy`). A family's fuel vectors carry its
probe set: don't append them to another capture's EntityFuelSystem files.
