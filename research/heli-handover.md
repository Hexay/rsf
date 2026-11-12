# Patrol heli handover (2026-11-12)

Branch `fix-events5`, worktree `/srv/agents/work/rf-heli3`.

## State

- Heli world check (`out/heli/cap3`): 1849/2660 (was 1841). Fixed: dump 40 (the m2 save's water
  junkpiles, Rigidbody compound shape poses) and dump 43 (Unity `Random` sin/cos = glibc on
  Linux). Remaining divergences: HELI.md § Physics, known gaps (h2 dumps 45–47 static-mesh ray
  1 ulp, oracle agrees with ours; h1 dump 48 after its break-orbit).
- Run: `(cd crates/rsf-server && RSF_HELI_WORLD=/srv/agents/work/rf-heli3/out/heli/cap3/server.log
  ../../tools/locked.sh build cargo test -q -j 4 -p rsf-server --profile sim --lib
  event_world::patrolheli -- --ignored --nocapture)` (background, ~5 min).
- Dump `i` (0-based) = scenario frame `33 + 32 i` for i ≤ 30, then `1024 + 96 (i − 31)`. Ours'
  `SimTime.frame` runs ~97 frames ahead of the scenario frame in debug traces.

## Next

1. Recapture (`data/scenarios/patrolheli.txt` header line, ~9 min, background): the probe now
   records `GetAppropriatePosition`'s return. Compare h1's break-orbit destination (origin
   `0x43cfe7a7 0x424241c4 0xc397b0a6`, ours hits terrain at (415.65363, −49.918495, −303.38007)
   then +range(50, 60)). Equal → the drift is in the flight between; add per-frame dumps.
2. Weapons (research/heli-weapons-scope.md): targets, door guns, strafe/rockets, flee need a
   capture with a target (scarecrow); nothing ported yet.

## Tools

- `mesh-sweep-check --cast "<ox oy oz dx dy dz r max mask>"` (hex bits, run from the repo root;
  r = 0: raycast): one query, PhysX 4.1.2 (terrain + map statics) vs ours. Entity colliders
  (junkpiles) are not in its scene.
- Vanilla's `OceanSimulation.GetHeight` probe positions are TerrainPushback origins only when the
  water trace runs (heli within ~7.5 m of the sea).
