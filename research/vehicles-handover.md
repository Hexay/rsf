# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles20` (from fix-vehicles19 3cdcdb92), worktree
/srv/agents/work/rf-veh16. Status and design: docs/server/VEHICLES.md § Horses, § Engines and
fuel (Kayak, AttackHelicopter, HotAirBalloon), § Player boats, § Shore drift, § MLRS, § World
check. Method list: `task rsre -- packet vehicles` (regenerate out/packets/26139947/vehicles.md:
it predates most ports).

## Install at merge

From out/truth-stage/veh19 (a full staged copy; gate with `RSF_REGRESS_TRUTH` on it) into
out/truth/26139947:
- components.json: the node-pose dumps `BalloonNodes`, `MLRSNodes`, `RamNodes`, `CatapultNodes`,
  `SiegeExplosiveNodes`; the balloon armor's `HealthThresholds` (fix-vehicles20).
- shore.1000.12345.bin, safezones.1000.12345.json.
- shore.2000.2026.bin, safezones.2000.2026.json (the bigmap; fix-vehicles20).

Raw runs: out/truth-stage/veh20-runs/{comp,big}.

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
- fix-vehicles20:
  - Regress blocker. Cause: window replays run off lockstep, on a free clock whose frames hit the
    1/16 s `FixedUpdate` grid only by chance (f32 `Time.time` exactly k/16). So MLRS realign sends
    fired at random frames (the "update after a mount" lines were a spawned MLRS's first chance
    step), and a balloon switched `On` never got FixedUpdate's fuel-off. It stayed global, and its
    later kill sent far players a destroy. Fix: `determinism::start::off_fixed_grid`; MLRS
    `VehicleFixedUpdate` and `balloon_ground` skip such windows. Also: restored MLRSs init after
    the combat data (they had no `Mlrs` at all before); `MLRS.OnChildAdded` storage ids
    (`link_storages`; 3 entries' state≠ −2). All 7 touched entries now pass at or below their
    ceilings.
  - sim.rs split: `sim/{mod,clock,rng}.rs`.
  - Battering ram swing (`vehicle/ram_attack.rs`, truth `ram_fields.rs`): see VEHICLES.md
    § Not ported. Ported, not vanilla-checked.
  - Balloon equipment (`vehicle/balloon_equip/`): VEHICLES.md § Boats and balloons. Repro script
    `data/repro/hab-armor.txt` (new bot step `rpci`: an RPC with one Int32). botfarm's repro
    replay now honours `RSF_REGRESS_TRUTH`.
  - Gotcha for later ports: the engine's `fixed_update` (and every `(time*16).fract()` gate:
    cargo, ch47, heli, bradley) has the same chance-grid behaviour off lockstep, on the live
    server too (the free 240 fps clock rarely lands on k/16). A step counter would fix the live
    server, but it moves every window replay's vehicle sends: plan it as its own change.

## Open (in the brief's order)

- Ram world check: tools/tap's scenario input needs a `SERVER_WantsAttack` driver (and a dump
  of head health/flags); then a data/scenarios/ram.txt capture (ram, On, a wooden wall ahead,
  driver mounted, attack).
- Catapult `SERVER_WantsFire`/`Fire`, siege explosive: not started. Recon notes: the catapult
  needs `launch_offset` as a parameter of `torpedo::try_fire_projectile_ent` (it is fixed at
  1.0; the catapult's is 0.25), `ServerProjectile.ignoreEntity` in `weapons/flight.rs`,
  `ForceExplode`, `ItemModCatapultBoulder` parsing (3 draws per projectile: X, Y spread, then
  the gravity factor), and loaded-ammo tracking (`CatapultAmmoContainer`, `Unused23`). Siege
  explosive = `DeployableSiegeExplosive` (lit by Hurt/Ignite, fuse `Range(min,max)`, spawns the
  boulder explosive at `ExplosionSpawnPoint` and `Explode()`s it, chain-lights neighbours in 2 m
  with line of sight).

- Deep-sea RHIB crews (queued by the coordinator, after siege and balloon): ours spawns them, but
  the boat AI's think and state update are TODO in `spawn_group/boat_tick.rs` (~113 ScientistNPC
  mismatch rows in the npcw1 world check, `task npc:world`). Port vanilla's RHIB/BaseBoat AI
  controller for deep-sea crews; check with npcw1 and the vehicles3-deepsea regress entry.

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
- HotAirBalloon:
  - Equipment leftovers: `Removed`'s `DelayNextUpgrade`, `Reserved8`, `IsSafe`.
  - `UpdateIsGrounded`: a balloon scenario capture would world-check it (not done).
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
