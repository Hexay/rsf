# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles23` (origin/master 96ddac4b, fix-vehicles22 merged), worktree
/srv/agents/work/rf-veh16. Status and design: docs/server/VEHICLES.md § Horses, § Engines and
fuel (Kayak, AttackHelicopter, HotAirBalloon), § Player boats, § Shore drift, § MLRS, § Siege
engines, § World check. Method list: `task rsre -- packet vehicles` (regenerate out/packets/26139947/vehicles.md:
it predates most ports).

## Install at merge

From out/truth-stage/veh19 (a full staged copy; gate with `RSF_REGRESS_TRUTH` on it) into
out/truth/26139947:
- components.json: the node-pose dumps `BalloonNodes`, `MLRSNodes`, `RamNodes`, `CatapultNodes`,
  `SiegeExplosiveNodes`; the balloon armor's `HealthThresholds` (fix-vehicles20).
- shore.1000.12345.bin, safezones.1000.12345.json.
- shore.2000.2026.bin, safezones.2000.2026.json (the bigmap; fix-vehicles20).

Raw runs: out/truth-stage/veh20-runs/{comp,big}.

Tap bin `out/tap-bin/veh19` adds the MLRS line to `rsf.dumpveh`; `out/tap-bin/veh23` the ram's
`r=` column (tools/tap ScenarioInput.Ram).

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

- fix-vehicles22: BoatAI (`spawn_group/boat_ai/`, VEHICLES.md § Not ported → deep-sea RHIBs).
  `task npc:world` before and after: `Tally { npcs: 387, state: 308, container: 308, pos_1m: 172,
  health: 383, target: 361 }` both. The ~113 misses are the 12 boat scientists' `pos` (100–350 m:
  vanilla's hulls move under buoyancy + thrust, ours have no rigid body); state/container/
  health/target already matched. No new "draws vanilla doesn't make": the f320 draws (HasFuel,
  OrbitState.GetRandomPointOnCircle, WanderState.PickNewMacroTarget ×3, WanderState.Update) land
  on vanilla's census. Gotchas: vanilla's det tap isolates BoatAI's own draws (RSF_DET_ISOLATE:
  `AvoidObstacles` uses `rand::shared::isolated_range("BoatAI")`), the nested state classes are
  on the shared stream; OnTick runs in the next frame's `ServerMgr.Update` (`BoatWorkQueue`);
  vanilla's boat positions per frame are in npcw1's det-invokes.txt (`AIDriverUpdateLoop … @x,y,z`).

- fix-vehicles23: catapult fire, `DeployableSiegeExplosive`, the battering ram's engine
  (`Kind::Ram`) and its world-check scenario (VEHICLES.md § Siege engines); MLRS launch offset
  0 (was 1); mount.rs split (`mount_anchor.rs`); tools/replay `vehicle_deaths` skips catapult
  ammo. Scratch decoders used for repro diffs: spawns/updates/destroys by net id over a tap
  jsonl (Entities field 1 → baseNetworkable uid 1 / prefabID 3).

## Open (in the brief's order)

- Catapult repro (`data/repro/catapult.txt`): 1/25 actions differ — an extra `update(target)`
  in the first `SERVER_WantsFire` (boulder ammo). Ours sends `UpdateLoadedAmmo`'s immediate
  update at the next DoRemoves heartbeat, 0.3 s after the shot; vanilla's comes 1.96 s after
  (its heartbeat phase in the window). Not a catapult bug: a heartbeat-phase question.
- Siege explosive: not vanilla-checked yet. Planner placement near the rally failed (monument
  proximity, line of sight); the script now `spawn`s the charges at `flat 0 0 14`, but in r7
  ours rejected the bot's post-teleport tick (AntiHack too_far → ForcePositionToParentOffset), so
  the spawns and the swing landed elsewhere (5/20 differ, all downstream of that). Next: a
  `teleport` to a known open spot instead of `flat`, or a data/scenarios capture.
- Ram world check `task ram:world` 367/903 (capture out/vectors/ram, tap bin
  out/tap-bin/veh23). The rest is the driver column: ours kills pl1 at the f600 dismount (no
  valid dismount point for the ram; vanilla dismounts). Next: the ram's dismount points, then a
  hit case (vanilla's spawned ram rolls ~7 m; pin its pose or spawn it settled).
- Catapult end state: fireballs now spawn (incendiary); their rest positions are ~0.5 m off
  vanilla's (`flame_explode` rolls; the replay's `fireballs` pins are only taken by
  `create_on_impact`/flame ticks, and our impact point is a step from vanilla's).
- Deep-sea RHIB hull motion (npc:world pos_1m 172/387; ~113 misses are 12 boat scientists).
  Not feasible as a port that matches to 1 m. Vanilla's hull is a PhysX rigid body moved by:
  `Buoyancy` per-point forces (`BuoyancyForceAccumulationBurst`: point size/force, random
  offsets, wave frequency/scale, flow direction) over `WaterSystem.GetHeightArray` with the
  deep-sea `OceanSimulation` (3 octaves, 256² spectra, 72 physics frames at 4 fps blended by
  Beaufort weather; data baked in the client bundles), MotorRowboat/RHIB thrust and rudder
  forces, drag, and the PhysX solver. Our PhysX path (`item_physics/physx/`) runs dropped items
  and bodies only ("Vehicles are not bodies", PHYSX.md); the hull's Rigidbody mass/inertia/
  centre of mass and convex colliders are not in truth, and the ocean simulation is not ported.
  Any ulp of drift in the wave height compounds over a 100–350 m track, so even a full port
  would need bit-exact ocean + PhysX to hit 1 m. What closes the world check instead: a pose pin
  in `tests/npc_world` from npcw1's det-invokes (`AIDriverUpdateLoop … @x,y,z` per frame) applied
  to each RHIB root, like replays' `vehicle_tracks`; the scientists ride its seats, so their
  `pos` follows (est. most of the 113 rows).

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
