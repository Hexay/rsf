# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles15` (from fix-vehicles14 + its e1934e57; origin/master not yet merged — it
lacked the fix-vehicles14 merge when this was written), worktree /srv/agents/work/rf-veh15. Status
and design: docs/server/VEHICLES.md § Engines and fuel (AttackHelicopter), § World check. Method
list: `task rsre -- packet vehicles` (out/packets/26139947/vehicles.md predates most ports: regenerate).

## Install at merge

`out/truth-stage/veh15/components.json` → `out/truth/26139947/components.json` (old one as `.prev`).
It is fix-vehicles13's 19:31 file (`AttackHeliFlarePoints` / `RocketMuzzles` / `TurretNodes`, staged
as out/truth-stage/veh13) plus 53 `TurretMuzzle` blocks; no other prefab differs. The vehicles3/4
world checks need it (the installed file lacks the attack heli's poses). Full staged dir for
`RSF_WORLD_TRUTH` / `RSF_REGRESS_TRUTH`: out/truth-stage/veh15-full (symlinks + that file).

## Done (fix-vehicles15)

- Riderless attack heli throttle: ours, not physics. `PlayerHelicopter.IsGrounded`'s wheel-less
  branch is a 0.5 m raycast (`engine/ground.rs` `heli_ray_grounded`); ours said never grounded.
  vehicles3 635 → **637/637**, vehicles4 594 → **635/637**.
- Turret: `WarmupTick`/`CanShoot`, `SpinUpWeapon.OnAddedRemovedToTurret` on attach,
  `muzzleYOffset` and the muzzle fire origin from truth `TurretMuzzle` (`turret::aligned_muzzle`).
- Probe hits on the turret/pod ports (porttags) and the clippy fix, as on master's merge.
- Gate: plain `tools/fixgate.sh` with `RSF_REGRESS_TRUTH=out/truth-stage/veh15-full` on fd13f844:
  green, 165/165 (porttags selected ALL). Docs-only commits since.
- World checks (2026-11-13, staged truth): vehicles 24865/25208, vehicles2 4611/4611, boats
  6674/6674, submarine 3137/3137, trains 1937/1937; io 25/25; events airdrop 67/67 and 11763/11763,
  patrol heli main 1855/2660, guns 151/166, strafe 77/314, flee 240/482 — all as documented in
  docs/server/HELI.md (fix-vehicles14's census change moved nothing).

## Open

- vehicles4: `ah.engines` 2 lines from f658 (both riders leaving). Not looked at.
- Turret: `InSafeZone` (`Reserved10`) needs `TriggerSafeZone` volumes (truth has none; the 1000 map
  has one safe-zone monument) — a cross-system port, not the turret's.
- Kayak: drafts in research/kayak-draft/ (not compiled): the model (`DriverInput` cooldowns +
  `OnPaddled`, the drag `TimeCachedValue` draw, the decay gate) and the server side (`ServerInit`
  draw + `BoatDecay`/`LowPriorityCheck` invokes, `BoatDecay`). To wire: `Kind::Kayak` + `pub mod
  kayak` + a `kayak` field on `Vehicle`; `Env` `holding_paddle` (active belt item `paddle`),
  `seat_index` (seats in net id order = `mountPoints`), `num_mounted`, `client_rpc_i32_pair`;
  `engine::server_init` must take Kayak before its fuel-fields filter; fixed-step and input
  dispatch; `invoke_actions` for both invokes; `clocks::decay::water_vehicle_decay` pub(crate); a
  start `TABLE` row for loaded kayaks. Verify the draw site name (`TimeCachedValue\`1.Get` assumed)
  from a capture. Scenario: `rsf.give` a paddle into the belt and select it (`UpdateActiveItem` via
  `rsf.call` — probe first); both seats drive.
- Not started: horses (RidableHorse), PlayerBoat, MLRS, siege engines; balloon
  `UpdateIsGrounded`/equipment; BaseBoat's `CheckDriftToShore` invoke (unregistered for every boat).

## Probe recipe (short det capture, own clone)

See git show a470e268:research/vehicles-handover.md § Probe recipe. vectors-run.sh copies
26139947 to `SERVER_DIR` (reflink); delete the clone after. Pass `OUT=` to vectors-run.sh: its
default `out/vectors/$SYSTEM` is the world check's capture. A components-only truth run:
`SERVER_DIR=<clone> DEST=out/truth-stage/x RSF_TRUTH_ONLY=components tools/truth-run.sh` (~3
min; a C# build error still deploys the previous DLL — check the build line). Never install into
shared out/truth before the merge; world checks take `RSF_WORLD_TRUTH`, regress `RSF_REGRESS_TRUTH`.
