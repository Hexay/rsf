# Patrol heli handover (2026-11-12)

Branch `fix-events6`, worktree `/srv/agents/work/rf-heli4`.

## State

- Main world check (`out/heli/cap3`, deterministic: a recapture gave the same score): 1855/2660.
  Up from 1849 with the Mono-wide terrain `GetHeight`.
- Guns world check (`out/heli/guns1`): 151/166. Targets, both door guns, damage, and the bot's
  death and removal all match. The only diff is a 1-ulp `TerrainPushback` pushVec.y at dump 2,
  and the pos.y drift downstream of it.
- h1's break-orbit drift: the seabed sweep's hit x is 0x43cfd3aa in ours and in the PhysX 4.1.2
  oracle, but 0x43cfd3a9 in vanilla. Unity's PhysX binary differs from the source build, so this
  is documented as a known gap (HELI.md § Physics). Not fixable without a closer PhysX oracle.
- Run (background, ~5 min each):
  `(cd crates/rsf-server && RSF_HELI_WORLD=<abs>/out/heli/cap3/server.log RSF_HELI_GUNS=<abs>/out/heli/guns1/server.log
  ../../tools/locked.sh build cargo test -q -j 4 -p rsf-server --profile sim --lib event_world::patrolheli -- --ignored --nocapture)`.

## Next (research/heli-weapons-scope.md)

1. Strafe/rockets/napalm: `State_Strafe_Enter` (a lost gun target + the `UpdateTargetList`
   roll; ours logs `State_Strafe_Enter not ported`), `FireRocket`, the rocket `ServerProjectile`.
   The scenario needs the bot to break line of sight for 6 s while a gun holds it.
2. Flee and danger/no-go zones, which need a BasePlayer attacker on the heli. After that,
   weakspots and the `helicopter` save message.
3. Safe zones and the deep-sea check in the target filters.

## Tools

- `crates/rsf-physx/target/release/mesh-sweep-check --cast "<ox oy oz dx dy dz r max mask>"`
  takes hex bits and runs from the repo root; r = 0 means a raycast. It runs one query through
  PhysX 4.1.2 (terrain + map statics) and through ours. Entity colliders are not in its scene.
  Build it with `--manifest-path crates/rsf-physx/Cargo.toml` (not a workspace member).
- Per-frame dumps (`rsf.dumpev` at `/1` steps) localize a drift to a frame and field.
- Vanilla's `OceanSimulation.GetHeight` probe positions are TerrainPushback origins only when the
  water trace runs, i.e. with the heli within ~7.5 m of the sea.
