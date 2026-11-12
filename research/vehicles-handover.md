# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles9` (fix-vehicles8 + origin/master), worktree /srv/agents/work/rf-veh9.
Status and design: docs/server/VEHICLES.md § Engines and fuel, § Trains, § World check,
§ Collision damage. Method list: `task rsre -- packet vehicles`.

## Done (fix-vehicles9)

- Trains (`rsf-vehicle` `train.rs` + `complete_train.rs`, server `engine/train.rs`): the 1000 map's
  tunnels have track (no 2000 world needed). Vectors data/vector-probes/trains.toml (all pass),
  `task trains:world` 1937/1937. `rsf.spawnat` (tap + ours) places the workcart and its driver
  underground: `GetIdealMountPoint` needs the seat visible from the player's eyes.
- Heli collision damage: ClockTap `heli_damage` (`DelayedImpactDamage` prefix: pending sum, max
  health) → `heli_damage.rs` (Hurt + `PlayerHelicopter.OnDied` riders); vehicles.txt drops a
  minicopter (h2) at f2800. `task vehicles:world` 18701/25208 (h2.health: 2 lines left).
- Submarine torpedo fire + `TorpedoFireFailed` + `LightToggle` (vectors pass; `task sub:world`
  3137/3137). Launch: `engine/torpedo.rs`; used-up torpedo stays listed until DoRemoves.
- Goal 4: `FinishStartingEngine` runs in a late invoke phase (vanilla's InvokeHandler.LateUpdate
  after the Update-phase scenario step) — the one-frame engine-start offset is gone.

## Open

- Train sync vars: the port queues `SendPackedSyncVarQueue`; the server does not send a train's
  `PackedSyncVar` yet (entity/sync_vars.rs needs a TrainEngine layout). Recent drivers
  (`ClearRecentDriver`) likewise only queued.
- Torpedo: no `torpedoFiringPoint` pose in truth (add to tools/truth VehicleDump), no
  `TorpedoServerProjectile` flight; its `GetWithInaccuracy` draw is missing on the server stream
  (the vector oracle takes it).
- Vehicles world check left: h1/s1/c1 flags (wheel/grounded/stationary physics), h2 engines/flags
  after the drop (`SetDefaultInputState`/`IsGrounded`), h2.health 2 lines at f2877.
- `CheckInvalidBoat` / `BoatActualDeath` stay in the early invoke phase (unverified).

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
Two captures can't share one server clone at once (the second fails in 1 s).
