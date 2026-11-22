# Projectile handover (fix-projectile, worktree /srv/agents/work/rf-projectile, logs out/projectile/)

Task: console-spawned ServerProjectile (rocket_basic) simulated as vanilla; a car-gib repro for fix-hurt.
Vanilla clone `/srv/agents/work/rust-builds/26139947-projectile`, k=22 (port 29540),
`BOTFARM_REPRO_RUN=projectile` (state out/botfarm/projectile/).

## Push 1: console-spawned TimedExplosive / ServerProjectile at rest (behaviour)

- Cause: `conn/admin_entity::spawn` → `lifecycle::server_init` never ran TimedExplosive.ServerInit (no
  `Explosive`, no fuse, no `Body`), and `flight::Body::new` left a projectile with zero velocity not moving.
- Fix: `weapons::server_projectile::server_init_spawned` (last in `lifecycle::server_init`): ServerInit +
  ServerInitPostNetworkGroupAssign for a TimedExplosive not restored and not armed by its spawner.
  `Body::new`: `moving` always (vanilla FixedUpdate → DoMovement until `impacted`), at rest facing
  `transform.forward`. New tag `ServerProjectile.FixedUpdate` (`fixed_update`, hit by rocket-spawn-ground,
  mortar-r1, vehicles-samdip2).
- Entry `rocket-spawn-ground` (r3, data/repro/rocket-ground.txt, `run --seed 1`: the seed puts the bot's car
  at (-263, 3.4, 440), so the rockets fall on bare terrain): branch 0/22 differ, master 2/22 (missing
  rocket_explosion effects).
- A/B vs eab451e41, 12 explosive/rocket entries (commit body): bytes identical except coverage.json.

## Push 2: unregistered capture car-gib-rocket (r7, data/repro/car-gib-rocket.txt, `run --seed 2 --segment 5`)

- Not in the regress set while it differs: its pinned toml is research/projectile/car-gib-rocket.toml
  (files in out/regress/car-gib-rocket/, source out/botfarm/projectile/r7). fix-hurt registers it
  (`git mv` it back to data/regress/, then lower the ceilings) in its gib push once it passes 0/33.
- Remaining diffs (branch fa91223ac): #21 ConsoleCommand @7.48 s missing `rpc client_setjustattacked(other)`
  (vanilla sends more per blast: module Hurt / PropagateDamageToModules); #28 ConsoleCommand @15.50 s
  missing `spawn item_drop` (vanilla spawns it 1.9 ms before destroying car_2mod_01 and its modules; ours
  destroys the same entities in the same frame without it); 31 state≠ at the end.

- 4 rockets on the modules kill the car; a 12-rocket grid (2.5 m apart, covering where the blasts push it)
  hits the wreck > 1 s after death until both sides destroy the car in the same frame (+0.08 s into the
  grid's action). Master 7/33 differ (6× missing destroy rocket_basic); branch 2/33: missing
  `client_setjustattacked` counts (#21) and the gib's `spawn item_drop` (#28, vanilla only) — fix-hurt's.

### How the capture was found


- Seed 2: `flat 0 0 16` + `spawn car_2mod_01 7` → car_2mod_01 at (-17.00, 31.30, ~-0.1), facing +x;
  modules 1module_cockpit_with_engine (300 hp) centred x≈-16.2, 1module_cockpit (360 hp) x≈-17.8.
- Rockets over module centres (x -16.2 / -17.8, y 33.5, z -0.2): vanilla and ours hit the same layer-13
  collider (vanilla probe: "Engine_A_COL"), hit points bit-exact in y (r4, r5, r6). The modules survive two
  hits (300 → 0.39..272, 360 → 191). Remaining replay diffs there: missing `client_setjustattacked` counts
  (car damage / PropagateDamageToModules path) and a missing `item_drop` at the car's death: fix-hurt's.
- Vanilla's blast pushes the car non-deterministically (r5 (-14.14, -0.24), r6 (-12.81, 2.30)), so a
  hard-coded second wave misses: hence the grid (a `spawn rocket_basic` at the bot lands on the terrain
  surface, where the first ray may start inside it).
- Why module centres: see the open divergence below; x -17 would test it, not the car damage.

## Open divergences

- Module-seam collider gap (physics, not projectile logic): a rocket at rest at (-17.00, 33.50, z) with
  z ∈ {-0.9, -0.2, 0.5} over the seam of the resting car above (r1, r2): vanilla's DoHitDetection
  TraceAll returns only the Terrain (layer 23, point y 31.28241: probe IsShootable/ProcessHit, r3-style
  probes) — its ray passes between the modules; ours hits module 1module_cockpit (layer 13) at y 32.5996 /
  32.5560 / 32.5777 (server.log `projectile … → hit owner`). Vanilla's collider name there is unknown
  (it isn't hit); ours' candidates are the cockpit's layer-13 boxes (`rsf-physics list --detail --prefix
  …/1module_cockpit.prefab`). Not worked around in code.
  Repro: data/repro/rocket-ground.txt run with `--seed 2` (the car lands under the rockets at x -17), probes
  data/probes-rocket.toml; compare vanilla `replay probes r<n>/probe.jsonl --fn ProcessHit` with ours'
  `projectile … → hit owner` lines in r<n>/replay/server.log. Hit at y≈32.56–32.60 = car-local y≈1.22–1.26
  over the seam (module-local z ≈ +0.8 from the cockpit's centre). Next step: name the cockpit part ours hits
  (print the hit's collider index in that debug line, then `rsf-physics list --detail`), and check its chain
  against vanilla's (a vanilla collider dump of a spawned car: SceneDump covers only the static world, so a
  probe `watch` on the module's colliders would be new tooling).
- Not wired (unreachable in these entries): ServerProjectile.AddSwim (rocket_sam, rocket_heatseeker swim;
  `server_projectile_port::add_swim` is ported, unwired), IsAnIgnoredAI (maincannonshell IgnoreAI=1),
  IsShootable (no ColliderInfo flags baked), TimedExplosive.WaterCheck/ExplodesUnderwater/BlindAnyAI/
  ReceiveCollisionMessages (port:queue TimedExplosive.ServerInit). `drag` is not read by vanilla's base
  DoMovement (only declared), so no drag port is missing.
- Panicking leaves: none added.

## Bots (task part 3)

- Thrown (grenade/C4/satchel: `weapons::thrown`, rigid body) and launched (`weapons::launcher::launch`,
  rocket launcher, heli/bradley/SAM/MLRS rockets, 40 mm) both end in `flight::tick`; launched ones share
  `server_projectile::{initialize_velocity, spawn, fixed_update}` with the console path.
- rsf-client shoots only a revolver (bot/templates/fight.rs). A rocket-launcher step is cheap: give
  rocket.launcher + ammo.rocket.basic, equip, the existing StartReload/Reload RPCs, then
  `BaseLauncher.SV_Launch` with eye pos, direction, bool (server side `weapons::launcher::sv_launch` exists).

## Files read

- out/decomp/26139947/src/Assembly-CSharp/ServerProjectile.cs:62-206 (FixedUpdate, DoMovement, ProcessHit)
- TimedExplosive.cs:258-300 (ServerInit, SetFuse, ProjectileImpact), :344-467 (Explode)
- BaseNetworkable.cs:542-568 (Spawn order); ModularCar.cs:551 (Hurt), :673-690 (ModuleHurt gib), :725-741
  (dies when every module is at 0), :745 (OnDied)
- out/combat/26139947/explosives.json: rocket_basic gravityModifier 0.25, radius 0, no swim;
  entities.json: explosionRadius 3.8, min 1.0, timer 8–10 s.
