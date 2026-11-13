# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles19` (from origin/fix-vehicles18, origin/master merged), worktree
/srv/agents/work/rf-veh16. Status and design: docs/server/VEHICLES.md § Horses, § Engines and
fuel (Kayak, AttackHelicopter, HotAirBalloon), § Player boats, § Shore drift, § MLRS, § World
check. Method list: `task rsre -- packet vehicles` (regenerate out/packets/26139947/vehicles.md:
it predates most ports).

## Install at merge

From out/truth-stage/veh19 (a full staged copy; gate with `RSF_REGRESS_TRUTH` on it) into
out/truth/26139947:
- components.json: the node-pose dumps `BalloonNodes`, `MLRSNodes`, `RamNodes`, `CatapultNodes`,
  `SiegeExplosiveNodes`.
- shore.1000.12345.bin.
- safezones.1000.12345.json.

Shore and safe zones are per world. The bigmap (2000/2026) has neither yet: dump them with
`RSF_TRUTH_ONLY=shore,safezones SEED=2026 SIZE=2000`.

Tap bin `out/tap-bin/veh19` adds the MLRS line to `rsf.dumpveh`.

## Done

- fix-vehicles17: RidableHorse (`task horse:world` 1001/1001, vectors 25/25).
- fix-vehicles18: PlayerBoat engine-free port (`rsf-vehicle` `player_boat/`), vectors 64 pass /
  2 skip (out/vectors/playerboat-vec2 → data/vectors; capture out/vectors/playerboat). Lockstep
  start-table rows: loaded PlayerBoat `CheckForPlayersAboard`/`BoatDecay`, loaded BaseBoat
  `CheckDriftToShore` (cadence only).
- fix-vehicles19:
  - Shore map in truth and `rsf_vehicle::shore`; `CalculateAdjustedMaxVelocity` vectors 2/2.
    Both vectors are within 20 m of shore, so the factor clamps to 0.3 and the check is weak.
  - `BaseBoat.CheckDriftToShore` (`vehicle/shore_drift.rs`). Not world-checked: it needs a
    7200 s capture.
  - MLRS (`vehicle/mlrs/`). `task mlrs:world` scores 120/903; the rest is ulps in TrueHitPos /
    HRotation (VEHICLES.md § MLRS). Safe zones are in truth (`world::safe_zones`).
  - Balloon `UpdateIsGrounded` + `CheckGlobal` (`vehicle/balloon_ground.rs`), not world-checked.
  - Boat-building scope for the coordinator: research/boat-building-scope.md.

## Open (in the brief's order)

- **Gate blocker (fix first).** On dcbfdd61, `tools/fixgate.sh` (`RSF_REGRESS_TRUTH=out/truth-stage/veh19`)
  passes build, porttags, tests and clippy. Regress fails 4 entries, each worse by 1–2 lines:
  hurt-chainsaw-s25 33>32, inv5-beartrap-s31 70>69, siege-wire-s2 37>35, siege-wire-s4 92>91.
  - Against another branch's run of the same entries, the extra lines are:
    - an extra `update(target)` on the MLRS ~0.2 s after a player mounts it (hurt-chainsaw,
      inv5-beartrap, siege-wire-s4);
    - in siege-wire-s2, `destroy hotairballoon/hab_storage/fuel_storage(other)` to a far player:
      the balloon at (700, 4, -676) leaves the global group.
  - Tried, numbers unchanged: restoring the MLRS settled (`mlrs/save.rs`); starting a loaded
    balloon `Grounded(true)`; ignoring flag changes before ServerInit. So the cause is elsewhere.
  - Next: bisect by disabling, one at a time, `balloon_ground` (the start-table invoke now
    dispatches), the `mlrs::fixed_update` NetworkDirty and `mlrs::save::save`, and rerun
    `replay regress run --fresh <4 names>` (~16 s plus the gate-lock wait).
  - Also check whether these windows' MLRS/balloon are `Restored` at all: they may be
    console-spawned inside the window, i.e. fresh.

PlayerBoat.cs is 2420 lines: read it in ranged slices (method list: `grep -nE '^\t(public|private|protected)[^=;]*\('`)
or through `task rsre -- xref`, never whole.

- PlayerBoat, server side: boat building comes first. Plan and work breakdown:
  research/boat-building-scope.md (scoped, not started). A world check can then run on
  data/scenarios/playerboat.txt (dumps exist: `[rsf-tap] pboat`).
- `HandleBeachedPushing`: the shore map is in place; not ported.
- MLRS leftovers:
  - The client RPCs (`RPC_SetTargetHitPos`, opens).
  - The rocket owner's kill credit.
  - Vector probes: none. The world check covers it.
- Siege engines: not started (beyond § Siege guns). Truth now has `RamNodes.damagePoint`
  (battering ram `ScanEntities`/`OnRamImpact`), `CatapultNodes.muzzle` and
  `SiegeExplosiveNodes.ExplosionSpawnPoint`.
- HotAirBalloon:
  - Equipment (`HotAirBalloonEquipment`, armor, `RPC_ReqEquipItem`, `RebuildMaxHealthFromEquipment`)
    and `PostServerLoad`: not started (HotAirBalloon.cs 278–470, 830–944).
  - `UpdateIsGrounded`: a balloon scenario capture would world-check it.
- Kayak vectors: no probes/oracle yet (`Kind::Kayak` in `vector/`).
- Horse leftovers: leading, hitching, equipment/double saddle, `ReplenishStaminaCore`, towing,
  ragdoll, collision damage; saved horses stay dormant records.
- Turret `InSafeZone` (`Reserved10`): truth now has the safe zones' centre and radius
  (`world::safe_zones`). `InSafeZone` intersects the trigger collider with the entity's bounds, so
  it may need the collider shape as well.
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
