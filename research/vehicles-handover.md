# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles22` (fix-vehicles21 af125f19 + origin/master c3cf808c), worktree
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

## Open (in the brief's order)

- Catapult `SERVER_WantsFire`/`Fire` (not started; siege.rs is at 300 lines: move the reload
  part into a `vehicle/catapult/` module first). Recon (Catapult.cs:276–361):
  - CanFire = `reloadProgress >= 0.4 && !Reserved4` (waterlogged skipped); force = progress;
    `num = Lerp(2,1,f)`, `num2 = Lerp(0.5,1,f)`; FireRecoil is rigid body (skip).
  - A non-driver passenger is ragdolled out of `muzzle` (`ProjectileSpawnPoint`; truth
    `CatapultNodes` in out/truth-stage/veh19 components.json) and nothing fires.
  - `CheckSphere(muzzle, 1, 1236994833)` → `Trace(pos + up*2 → muzzle, 10 m)`: on a hit the
    shot starts at `hit.point − up` and every projectile `ForceExplode`s.
  - Boulder (`loadedAmmoDef == catapult.ammo.boulder`; items.json `ItemModCatapultBoulder`:
    3 small g 0.05, 3 mid g 0.1, 1 large g 0.2, spread 6): per projectile `Euler(Range(±6),
    Range(±6), 0) * muzzle.forward`, `FireProjectile(prefab, pos, dir, shooter, 0.25, 30*num2)`,
    then `gravityModifier *= num * Range(1−g, 1+g)`; then `loadedAmmoItem.UseItem()`.
  - Other ammo: `TryFireProjectile(ammo storage, CATAPULT_BOULDER, …, 0.25, 30*num2)` (needs
    `launch_offset` as a parameter of `torpedo::try_fire_projectile_ent`), `gravityModifier *=
    num`. Both set `ignoreEntity = this` (add an ignore owner to `weapons::explosive::Explosive`
    and filter it in `flight::cast`) and `shooter.MarkHostileFor()`.
  - Then progress 0, `timeSinceLastFire`, the fire effect (`fireEffects` by loaded def, else
    `dryFireEffectPrefab`, broadcast at the catapult), `CLIENT_Fire` to the group.
  - `UpdateLoadedAmmo` (CatapultAmmoContainer.OnItemAddedOrRemoved): `SetFlagLocal(Unused23)` +
    snapshot; poll the storage like `engine/rockets.rs` `Seen`. `AttemptMount` refuses while
    `Unused23`. Save: `catapult.ammoType`.
- Siege explosive `DeployableSiegeExplosive` (not started; 138 lines): Hurt (unlit) scales damage
  to 0, sets `Reserved1` (lit), `Invoke(ActuallyExplode, Range(3,10))`; `Ignite` same; a splash
  unlights and cancels; PostServerLoad of a lit one re-rolls the fuse. ActuallyExplode spawns
  `ExplosionEffect` at `ExplosionSpawnPoint`, sets its creator, `Explode()`s it, runs
  `ExplosionImpact` at `position + EffectOffset`, `Hurt(3, Heat)`s each unlit neighbour within
  `NeighbourExplodeRadius` (2) of `CenterPoint` that `CanSee` its spawn point, then `Kill()`s.
- Ram world check: tools/tap's scenario input needs a `SERVER_WantsAttack` driver (and a dump
  of head health/flags); then a data/scenarios/ram.txt capture (ram, On, a wooden wall ahead,
  driver mounted, attack).
- BoatAI leftovers: VEHICLES.md § Not ported (deep-sea RHIBs). The pos rows need the RHIB rigid
  body (PhysX boat + buoyancy) or a pose pin from det-invokes for the world check.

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
