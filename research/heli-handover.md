# Patrol heli handover (2026-11-12)

Branch `fix-events7` (from fix-events6), worktree `/srv/agents/work/rf-heli5`.

## State

- Ported this round: strafe/orbit strafe/rockets/napalm, danger and no-go zones, weakspots,
  flee, the `helicopter` save message, the deep-sea target filter (docs/server/HELI.md § Ported).
- World checks: main (`out/heli/cap3`) 1855/2660, guns (`guns1`) 151/166, both unchanged.
  Strafe (`strafe2`) 77/314 and flee (`flee2`) 240/482: every state, rocket, zone, weakspot,
  flee and fireball count matches; the remaining diffs are pose ulps/mm drift from known
  PhysX-scene gaps (HELI.md § Physics, Known gaps).
- Convars are `heli.*` (vanilla `[Factory("heli")]`); `patrolhelicopter.*` lines did nothing in
  vanilla either.
- Run all four (background, ~1 min warm):
  `(cd crates/rsf-server && RSF_HELI_WORLD=<abs>/out/heli/cap3/server.log ../../tools/locked.sh build cargo test -q -j 4 -p rsf-server --profile sim --lib event_world:: -- --ignored --nocapture)`.

## Update (fix-events9)

- Terrain raycast is now PhysX-exact: strafe 77 → 170/314 (`RefreshTargetPosition` matches).
  Main, guns and flee unchanged; the reported regression was not one (scores equal the above).
- Guns/strafe/flee share one origin: the static capsule sweep onto the harbor_2 pole (HELI.md Known
  gaps).

## Update (fix-events10)

- The bake runs RandomDestroy/DestroyIfInMonumentNoBuildZone (`colliders5.bin`): flee 240 → 249.
- Static capsule sweeps have PhysX's scene layer. The pole cast is now 1 ulp in pushVec; vanilla's
  PhysX-Custom differs from 4.1.2 there (events-handover.md Next 1).

## Open

1. Safe zones in the target filters: ours has no `TriggerSafeZone` volumes. Needs monument
   trigger data (truth dump on bigmap, see memory "Truth monument triggers").
2. The strafe check's cover box dies one rocket early in vanilla (HELI.md Known gaps); no
   probe of `Hurt` was recorded. Probe `BaseCombatEntity.Hurt` on the box to settle it.
3. Orbit strafe has no capture yet: a scenario where a danger-zone strafe starts while orbiting.
4. Map marker (`CreateMapMarker`), `FleeMarkerId` syncvar, a zone's parent entity, `SeekerTarget`.

## Tools

- `crates/rsf-physx/target/release/mesh-sweep-check --cast "<ox oy oz dx dy dz r max mask>"`
  takes hex bits and runs from the repo root; r = 0 means a raycast. It runs one query through
  PhysX 4.1.2 (terrain + map statics) and through ours. Entity colliders are not in its scene.
  Build it with `--manifest-path crates/rsf-physx/Cargo.toml` (not a workspace member).
- Per-frame dumps (`rsf.dumpev` at `/1` steps) localize a drift to a frame and field.
- `rsf.hit <target> <attacker> <amount> <DamageType> [bone]`: scenario damage through
  `OnAttacked` (tap `ScenarioHit.cs`, ours `combat::hit::scenario_hit`).
- The world check prints our tokens on "only ours" lines.
