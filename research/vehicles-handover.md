# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles18` (from origin/fix-vehicles17, origin/master merged at f15a0e76), worktree
/srv/agents/work/rf-veh16. Status and design: docs/server/VEHICLES.md § Horses, § Engines and
fuel (Kayak, AttackHelicopter), § Player boats, § World check. Method list: `task rsre -- packet
vehicles` (regenerate out/packets/26139947/vehicles.md: it predates most ports).

## Install at merge

Nothing in truth. Tap bin `out/tap-bin/veh18` is built from this branch (tools/tap
`ScenarioBoat.cs`: `rsf.bbsat`, `rsf.dumpboat`; `rsf.fuel` takes a SmallEngine). New vectors in
data/vectors (`PlayerBoat.*`, `Sail.*`, `SmallEngine.*`).

## Done

- fix-vehicles17: RidableHorse (`task horse:world` 1001/1001, vectors 25/25).
- fix-vehicles18: PlayerBoat engine-free port (`rsf-vehicle` `player_boat/`), vectors 64 pass /
  2 skip (out/vectors/playerboat-vec2 → data/vectors; capture out/vectors/playerboat). Lockstep
  start-table rows: loaded PlayerBoat `CheckForPlayersAboard`/`BoatDecay`, loaded BaseBoat
  `CheckDriftToShore` (cadence only).

## Open (in the brief's order)

PlayerBoat.cs is 2420 lines: read it in ranged slices (method list: `grep -nE '^\t(public|private|protected)[^=;]*\('`)
or through `task rsre -- xref`, never whole.

- PlayerBoat, server side: nothing runs it yet. Needs boat building first (`BoatBuildingStation`
  ServerInit/EnterEditMode/FinishBuilding/CreateBoat, `BoatBuildingBlock` health/mass,
  `PlayerBoat.Init`: parenting blocks and deployables, `CalculateHealth/Mass/Buoyancy`,
  `SwitchToVehicle`), then an ECS model (pieces = children by type, the vector builder in
  `vector/player_boat.rs` shows the fields) and a world check on data/scenarios/playerboat.txt
  (dumps exist: `[rsf-tap] pboat`). Vanilla's build area is 18 × 10.5 × 33 m, centred 18 m behind a
  deployed station (log of the capture).
- Shore map: `TerrainTexturing` mainland/deep-sea `ShoreVectors` (+ `ShoreMapSize`,
  `ShoreDistanceScale`, deep-sea bounds) are not in truth. Unblocks `CalculateAdjustedMaxVelocity`'s
  2 skipped vectors, `HandleBeachedPushing` and `BaseBoat.CheckDriftToShore` (also needs
  `HasConnections` and a TraceAll). Add to tools/truth (`WorldDataDump`), stage, then port
  `GetCoarseVectorToShore`/`GetCoarseDistanceToShore` (bilinear over the map, TerrainTexturing.cs
  76–209).
- MLRS (MLRS.cs, 812 lines): `PlayerServerInput` (up/down/left/right → inputs), `VehicleFixedUpdate`
  (broken timer, `UpdateStorageState` flags `Reserved8`, target moves 75 m/s clamped to the terrain
  and `GetWaterOrTerrainSurface`, `HitPosToRotation` via `Ballistics.GetAimToTarget`, realigning,
  `TryGetPhysicsProjectileHitPos` is physics), `Fire`/`FireNextRocket` (0.5 s, `insideUnitCircle`
  draws, `TryFireProjectile` shared with the torpedo), `EndFiring` (aiming module condition,
  Broken). Not started.
- Siege engines: not started (beyond what § Siege guns lists).
- HotAirBalloon `UpdateIsGrounded`: `OverlapSphere(groundSample, 1.25, 1218511105)` then
  `CheckGlobal` → `EnableGlobalBroadcast`. `groundSample`'s local pose is not in truth (add to
  tools/truth `VehicleDump`); ours has only `groups::set_global_broadcast` (no unset). Equipment
  (`HotAirBalloonEquipment`, armor): not started.
- Kayak vectors: no probes/oracle yet (`Kind::Kayak` in `vector/`).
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
writes data/vectors/; ~2 min for 1400 frames). A probe's `graph` needs `parentEntity.uid` for
a piece's vectors to reach its vehicle. A scenario near the shore meets static colliders (seat
clipping, dismount points): use open water (`rsf.spawnat … y 0`); a horse wants flat field (map
query: `(-45,100)`).
