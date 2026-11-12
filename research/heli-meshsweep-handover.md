# Patrol heli after the mesh sweep (handover, 2026-11-12)

Branch `fix-events4`, worktree `/srv/agents/work/rf-heli2`. Mesh sphere sweeps are bit-exact
vs PhysX 4.1.2 (docs/physics/PHYSICS.md § Sphere sweeps); gated `FULL=1` (156/156 regress, no
entry moved).

## State

- Heli world check (`out/heli/cap3`): 1841/2660, first divergence dump 40 (was 37).
- Cause (HELI.md § Physics, known gap): from f1872 h1 flies at ~5 m over open sea. Vanilla's
  `TerrainPushback` to-destination cast hits something ~52 m out (push.y 24 more than ours:
  `terrainPushForce 50 × (1 − d/100)`), near (397, 1–6, −310). `mesh-sweep-check --cast` with
  f1872's exact args: PhysX (terrain + statics) and ours both miss, no map prefab within 60 m.
  The vanilla run has `JunkPileWater.UpdateNearbyPlayers` draws, so water junkpiles (World-layer
  colliders floating at sea level) exist there and ours spawns none.
- Next: recapture with water junkpiles killed at frame 1 (data/scenarios/patrolheli.txt; capture
  line in its header, ~9 min, background), or dump their poses and spawn them on ours. Then
  `RSF_HELI_WORLD=<abs>/out/heli/<cap>/server.log` world check (absolute path: the test's cwd is
  the crate).

## Tools

- `mesh-sweep-check --parts 200 --n 200` (`UNIT=1`): random sweeps, PhysX vs ours. `--cast
  "<ox oy oz dx dy dz r max mask>"` (hex bits): one cast vs terrain + static colliders on the mask.
  Build: `(cd crates/rsf-physx && ../../tools/locked.sh build cargo build -q -j 4 --release --bin mesh-sweep-check)`.
- To get a cast's exact args, add a temporary `tracing::debug!` of origin/dir/radius/max bits in
  `events/heli/flight.rs::terrain_pushback` and run the world check with
  `RUST_LOG=rsf_server::events::heli::flight=debug,rsf_server::events=warn`.
- `colliders4.bv4` (`task physics:bv4`) must be rebaked with colliders4.bin (bake-all.sh does).

## After dump 40

Guns + targeting, strafe/rockets, flee/zones, weakspots/save: research/heli-weapons-scope.md
(each needs its own vanilla capture with a player-type target; probe it on vanilla first).
