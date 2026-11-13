# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles16` (from origin/master 985b256c, which holds fix-vehicles15), worktree
/srv/agents/work/rf-veh16. Status and design: docs/server/VEHICLES.md § Engines and fuel (Kayak,
AttackHelicopter), § World check. Method list: `task rsre -- packet vehicles` (regenerate
out/packets/26139947/vehicles.md: it predates most ports).

## Install at merge

Nothing: no truth change (the shared out/truth/26139947/components.json already holds veh15's).
Tap bin `out/tap-bin/veh16` (Kayak dump, `ItemId` scenario args) is built from this branch.

## Done (fix-vehicles16)

- Kayak, wired from fix-vehicles15's drafts: `DriverInput` strokes and per-seat cooldowns,
  `OnPaddled`, `fixedDragUpdate`, `BoatDecay` / `LowPriorityCheck` invokes (fresh: ServerInit;
  loaded: start table). Draw site confirmed from the capture: `ServerMgr.FixedUpdate` (the
  generic `TimeCachedValue<T>.Get` is not census-patched). Paddle equip probed: `rsf.call <p>
  UpdateActiveItem <p>/belt/0` works on both sides (tap `Parse` takes an `ItemId` as an item ref).
  `task kayak:world` **637/637** (out/vectors/kayak).
- vehicles4's 2 lines (f658–659): analysed, physics (VEHICLES.md § Engines and fuel, after the
  vehicles3/4 scores). Not fixable without the body or a pinned `IsGrounded`; a cheap next step is
  a ` gr=` IsGrounded column in the tap's heli dump and a pin like `FlagPins`.
- `DismountPlayer`'s kill branch logs each point's verdict (`dismount_pos::explain`).

## Open

- Kayak vectors: no probes/oracle yet (data/vector-probes has no kayak.toml); the world check covers
  the ported state bit for bit. Needs `Kind::Kayak` in rsf-vehicle `vector/` (`KNOWN`, build,
  oracle answers for `holding_paddle` / `seat_index` / `num_mounted`).
- Turret `InSafeZone` (`Reserved10`): needs `TriggerSafeZone` volumes (truth has none).
- BaseBoat `CheckDriftToShore`: unregistered for every boat. Fresh boats' first run is at 7200 s,
  loaded ones' at 120 s (`InvokeRandomized(…, 120, 120, 12)`: a start-table row is the cheap,
  census-relevant part); the drift itself needs `TerrainTexturing.GetCoarseVectorToShore` (not in
  truth) and `HasConnections`.
- Not started: horses (RidableHorse: vanilla's run them, the kayak capture shows
  `RidableHorse.MovementsUpdate` / `UpdateOnTerrain` draws every fixed step), PlayerBoat, MLRS,
  siege engines; balloon `UpdateIsGrounded`/equipment.

## Probe recipe (short det capture, own clone)

`cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<x>`,
then from the worktree: `OUT=out/vectors/<sys> FRAMES=720 PORT=<free> SERVER_DIR=<clone>
TAP_BIN=out/tap-bin/<name> RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-720 RSF_SCENARIO=$PWD/data/scenarios/<sys>.txt
tools/locked.sh vanilla sh tools/determinism-run.sh` (~2–3 min, background); delete the clone
after. More: git show a470e268:research/vehicles-handover.md § Probe recipe. A scenario near the
shore meets static colliders (seat clipping, dismount points): use open water (`rsf.spawnat … y 0`).
