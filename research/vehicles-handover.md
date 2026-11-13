# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles17` (from origin/fix-vehicles16, origin/master merged at 6861ab4b), worktree
/srv/agents/work/rf-veh16. Status and design: docs/server/VEHICLES.md § Horses, § Engines and
fuel (Kayak, AttackHelicopter), § World check. Method list: `task rsre -- packet vehicles`
(regenerate out/packets/26139947/vehicles.md: it predates most ports).

## Install at merge

Nothing: no truth change. Tap bin `out/tap-bin/veh17` (horse ` r=`/` p=` dump, `rsf.breeds`) is
built from this branch; the tap source change (tools/tap ScenarioHorse.cs) ships with it.

## Done (fix-vehicles17)

- RidableHorse: `ServerInit` draws/invokes, `PlayerServerInput`, stamina, the fixed step's state
  machine, `CLIENT_HorseUpdate`/`CLIENT_Stand`, `MaxMounted` (Reserved11 = saddle capacity).
  `task horse:world` **1001/1001** (out/vectors/horse); vectors (data/vector-probes/horse.toml)
  25/25. A gallop into rough ground ragdolls the horse: out/vectors/horse-crash is such a
  capture (model fields match up to the ragdoll at f502; the ragdoll is not ported).

## Open (in the brief's order)

- PlayerBoat: needs boat building (BoatBuildingStation, BoatBuildingBlock, `Init`, blocks'
  health/mass/buoyancy, sails/engines forces, deploy-and-edit); PlayerBoat.cs is 2420 lines. Scope
  it first: the engine-free parts (`CalculateAdjustedMaxVelocity`, `CalculateDesiredDrag`,
  `CurrentThrust`, `EngineOnEligible`, `CheckForPlayersAboard`/`PowerDown`, `BoatDecay`) can go
  into rsf-vehicle with vectors before any building exists.
- BaseBoat `CheckDriftToShore`: unregistered for every boat. Fresh boats' first run is at 7200 s,
  loaded ones' at 120 s (`InvokeRandomized(…, 120, 120, 12)`: a start-table row is the cheap,
  census-relevant part); the drift itself needs `TerrainTexturing.GetCoarseVectorToShore` (not in
  truth) and `HasConnections`.
- MLRS, siege engines, balloon `UpdateIsGrounded`/equipment: not started.
- Kayak vectors: no probes/oracle yet. Needs `Kind::Kayak` in rsf-vehicle `vector/` (`KNOWN`,
  build, oracle answers for `holding_paddle` / `seat_index` / `num_mounted`).
- Horse leftovers: leading, hitching, equipment/double saddle, `ReplenishStaminaCore`, towing,
  ragdoll, collision damage; saved horses stay dormant records.
- Turret `InSafeZone` (`Reserved10`): needs `TriggerSafeZone` volumes (truth has none).
- vehicles4's 2 lines (f658–659): physics; a ` gr=` IsGrounded column + pin would close them.
- mount.rs is over 300 lines (pre-existing): split it on the next change there.

## Probe recipe (short det capture, own clone)

`cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<x>`,
then from the worktree: `OUT=out/vectors/<sys> FRAMES=720 PORT=<free> SERVER_DIR=<clone>
TAP_BIN=out/tap-bin/<name> RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-720 RSF_SCENARIO=$PWD/data/scenarios/<sys>.txt
tools/locked.sh vanilla sh tools/determinism-run.sh` (~2–3 min, background); delete the clone
after. Vectors: `SYSTEM=<sys> … tools/locked.sh vanilla sh tools/vectors-run.sh` (same scenario,
writes data/vectors/). A scenario near the shore meets static colliders (seat clipping, dismount
points): use open water (`rsf.spawnat … y 0`); a horse wants flat field (map query: `(-45,100)`).
