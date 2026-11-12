# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles12` (origin/master merged), worktree /srv/agents/work/rf-veh12. Status and
design: docs/server/VEHICLES.md § Engines and fuel, § World check. Method list:
`task rsre -- packet vehicles`.

## Done (fix-vehicles12)

- Scenario world checks re-run with and without the bots' metabolism `Reset` (2026-11-12, same
  scores both ways): io 25/25, airdrop 67/67, cargo 11763/11763, vehicles 24865/25208, vehicles2
  4611/4611 (3074 without the reset), boats 6674/6674, sub 3137/3137, trains 1937/1937.
- Patrol heli checks are red on this tree and were red before any change here (heli 1855/2660,
  guns 151/166, strafe 77/314, flee 240/482). First diff: 1-ulp `pushVec.y`/`pos.y` at dump 2,
  physics, not draws; not the truth's components.json (same on `.prev`). Candidates since
  b769cd5c touching physics/height: 3914eb0e (cargo ship), 78b8ab1b (spawn). Events agent's.
- `event_world::run_scenario` fills `census::VanillaIds` from the log's tagged spawns (every
  scenario world check; vehicle_world no longer sets its own).
- Vectors: data/vector-probes/vehicles2.toml (capture: out/vectors/vehicles2-vec). DPV
  PlayerServerInput / MeetsEngineRequirements / LightToggle / VehicleFixedUpdate and
  HumanFuelSystem.* pass (66). Oracle: `vector/rider.rs` (driver metabolism), `vector/dpv.rs`.
- Fix from the vectors: a fuel item's MaxStackable takes the tank's `maxStackSize` (DPV
  `CL_SetFuel` ticks were 2/500, vanilla 2/100).
- AttackHelicopter port (`rsf-vehicle` `attack_heli.rs`, server `engine/attack.rs`): engine,
  lights, fire-failed RPCs, gunner view. Unchecked: see Open.

## Open

- Capture data/scenarios/vehicles3.txt (header line, ~10 min on an own clone) and run
  `task vehicles3:world`; fix seats/positions if AttemptMount picks differently.
- `DiverPropulsionVehicle.SendClientFuelInfo` vectors: add the tank's `inventory.maxStackSize` to
  the probe state and the oracle's `tank()`, recapture, copy the file.
- Left in vehicles world check: physics only (h2's fall, h1's resting tilt) — VEHICLES.md.
- Not started: hot air balloon remainder, horses, PlayerBoat, Kayak (mostly physics + a drag
  `TimeCachedValue` draw), MLRS, siege engines (recon: out/packets/26139947/vehicles.{md,json}).

## Probe recipe (short det capture, own clone)

See git show a470e268:research/vehicles-handover.md § Probe recipe. vectors-run.sh copies
26139947 to `SERVER_DIR` (reflink); delete the clone after. A 1600-frame capture took 20 min
under memory pressure. Copy only the new family's vector files into data/vectors (fuel files
carry their capture's probe set).
