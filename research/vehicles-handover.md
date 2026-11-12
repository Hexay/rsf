# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles11` (from fix-vehicles10, origin/master merged), worktree
/srv/agents/work/rf-veh11. Status and design: docs/server/VEHICLES.md § Engines and fuel,
§ World check. Method list: `task rsre -- packet vehicles`. Stopped at the token budget: no
VEHICLES.md update yet. Fold this file's "Done" into it once the ports below are checked.

## Done (fix-vehicles11, not yet world-checked unless stated)

- `PlayerHelicopter.ServerInit`: `UpdateNetwork` (0, 0.2, 0.05) and `DecayTick` (Range(30, 60)
  draw; cadence only) go on lockstep's invoke list (`vehicle/update.rs` `heli_server_init`,
  `Vehicle.lockstep`; `invoke_handler::run` → `heli_update_invoke`, which skips `track::UpdatePins`).
  Off lockstep the heli keeps the vehicle-local cadence.
- Vanilla recapture with `RSF_DET_INVOKES=0-3200`: out/vectors/vehicles11 (same census as
  out/vectors/vehicles; probe.jsonl deleted). `task vehicles:world` with
  `RSF_VEH_WORLD=out/vectors/vehicles11/server.log`: **21910/25208** (21932 on the old capture
  before the change). Left: h1.engines 2934 lines, h1.flags 8, h2.engines 362, h2.flags 127. At
  f64 to f65, vanilla's h1 has no wheel flags (896 = Reserved1–3) and ours does. The lockstep
  cadence alone does not close `lastEngineOnTime`. Next step: diff the h1 `h=` field 7 per frame,
  and check whether vanilla's first `UpdateNetwork` runs before or after the spawn's wheels
  settle (its first DoTick is at due 0, in that frame's LateUpdate).
- Pedal bike `HumanFuelSystem` (`rsf-vehicle` `human.rs`; `FuelSystem.human` dispatch in
  `fuel.rs`; quirk `pendingFuel += seconds + fuelUsedPerSecond`, so once past 1 it eats every
  tick), sprint (`ride.rs`: `SprintPercentRemaining`, `WantsSprint` slope hysteresis, `Reserved9`),
  `Bike.GetFuelFraction` = `GetFuelAmount / 100` in `BikeUpdateSP`/`BikeUpdate`. Truth
  `EngineFields.human` (percentFood, sprintTime, sprintRegenTime). Server env: `engine/human.rs`
  (driver metabolism, `localEulerAngles.x`).
- DPV (`rsf-vehicle` `dpv.rs`, `Kind::Dpv`, inputs in `Sub`): PlayerServerInput (fresh
  FORWARD/BACKWARD starts it), `MeetsEngineRequirements` = AnyMounted, `CL_EngineStartFailed`,
  `UpdateMovementState` (`Reserved6` = asleep && unmounted; asleep is pinned from the dump's flags,
  else true), CheckEngineState, the burn → `CL_SetFuel`, LightToggle `Reserved5`, OnPlayerMounted
  and tank-change `SendClientFuelInfo`, the ServerInit decay draw. The scenario mounts a DPV on
  itself. Not ported: `CL_UpdateCosmetics` (a DPV has no `Vehicle` component: it is not a
  BaseVehicle), water depth/dismount, AttemptMount's `CL_MountingBlocked`.
- Tugboat (`boat.rs`, `Boat.tug`): `SetFuelAmount` around the base step, lights off with the
  engine, `LightToggle` (driver only), horn `Reserved18` on FIRE_PRIMARY.
- Tap: `rsf.dumpveh` prints DPVs (`d=UpDownInput:timeSinceLastUsed`) and pedal bikes
  (`k=SprintPercentRemaining:fuelFraction`); `rsf.fuel` takes a DPV. Ours matches (`engine/dump.rs`).
- Splits: `vehicle/seats.rs`, `engine/{boat,net,tank}.rs` (files ≤ 300 lines).

## Open

- **Gate red** (FULL=1 on 38c61710, out/gate/rf-veh11-20261112-162438): build, tests, clippy and
  porttags ok; regress 163/165. combat5-flame-s26 and vehicles3-deepsea are each one entry worse
  (57 > 56; the two report the same numbers, so it is probably one window). Suspects: the
  DPV's new `Engine` component (Reserved6 / `CL_SetFuel` in replays), the
  `DiverPropulsionVehicle.ServerInit` / `PlayerHelicopter.ServerInit` draws, or the heli lockstep
  invoke. Replay the entry and check its first divergence before anything else.

- **vehicles2 world check not run.** Capture out/vectors/vehicles2 (data/scenarios/vehicles2.txt,
  tap-bin veh11, with det-invokes) has pb and dp. Its tug section is void: vanilla's
  `rsf.call tg AttemptMount pl2 False` threw, and pl2 was gone afterwards. That is probably the
  spawn at dy 21 under the deck, or the tug's mount needing a `TriggerParent`. Fix the tug spawn
  or mount in the scenario, recapture, then `task vehicles2:world` and fix the diffs. Bot
  metabolism may tick differently on our side and vanilla's, which would move the `k=` fraction.
- Swap out/vectors/vehicles11 into out/vectors/vehicles once the heli lines move up (the test's
  default path).
- Not started: hot air balloon remainder, AttackHelicopter, horses, PlayerBoat, Kayak, MLRS, siege
  engines (recon: out/packets/26139947/vehicles.{md,json}).
- No vectors for the new ports: the oracle (`rsf-vehicle` `vector/`) has no driver-metabolism or
  DPV nodes. They are checked by the world check only.

## Probe recipe (short det capture, own clone)

See the previous handover (git show a470e268:research/vehicles-handover.md § Probe recipe). Own
clone /srv/agents/work/rust-builds/26139947-veh11 (delete it when done).
