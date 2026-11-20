# Port harness: heli known fails (harness4, 2026-11-20)

Branch `fix-harness4` (origin/master at 5870e03d). Base: research/harness3-handover.md, PROBES.md § Vectors.

## Result (local, `REMOTE_SLOTS=0`, out/harness4/v5.log)

`vectors: 542 pass, 134 known, 237 skip, 0 fail` (master: 77 heli known; now 4). The task's H1 was already
fixed by events1 on master; master's known.txt had re-split the rest into H2/H3/H4/H6/H7/H8.

| cause (master) | before | after | fix |
|---|---|---|---|
| H6 group 2 on a mid-ServerInit save | 7 | 0 | bench: a saved node without a group leaves the one its restore joined (`hold_no_group`) |
| H3 component-`this` callee ent | 18 (+8 TurretThink) | 0 | `probe::ProbeHost` (PatrolHeli, Gun, Anim) + `probe::host_scope` (with_heli, bench); `#[hit(host = true)]` for instance methods without a part param (GetThrottleForDistance, GetRandomMapPosition, GetRandomOffset, GetAppropriatePosition) |
| H7 rotation 1 ulp | 22 | 0 | bench skipped a part node holding only `transform.rotation`; `write_pose` re-stored an already stored quaternion and re-derived Euler on restore |
| H8 host transform.rotation | 6 | 0 | `transform.rotation` part field on PatrolHeli; a pose key is set when ours models it with a setter (`fields::settable`) |
| H4 no colliders | 2 (+8) | 0 | bench keeps `content.physics`; restore drops each vector's entity colliders (else they leak into later traces) |
| H2 pos.y | 14 | 2 | 12 were the physics drop; the last 2 + TerrainPushback 2 = H9 |
| H9 (new) waves | — | 4 | port limit: TerrainPushback's water trace sees OceanSimulation waves (~0.012 m), ours the calm plane |

## Real divergences fixed (live code)

- `HelicopterTurret.TurretThink` / `UpdateTargetVisibility`: ours skipped the second `HasTarget()` call
  when the target was none (`Option::filter`); vanilla calls it (callee order only, no state change).
- `write_pose` (heli/flight.rs): double store of `transform.rotation` (store is not idempotent) and Euler
  re-derived for an unchanged rotation; now keeps the transform's angles while the quaternion is unchanged.
- Regress (filtered, -j 2): deaths-helispawn-s21, hurt2-helikill-s1, vehicles4-helispawn-s27 PASS
  (out/harness4/g1-regress.log).
- UpdateAnimation/UpdateLastPosition: the 8 UpdateAnimation vectors pass now (the split landed with events1).

## Merge with master (d6a76004)

- One rotation hold: master's `spawn_records(…, before_init)` holds every saved node's recorded
  quaternion before ServerInit (covers the heli's H7). Harness4's own H7 holds were removed as
  redundant (vectors unchanged without them): `write_pose` keeping the transform's Euler angles, and
  the bench building a part node holding only `transform.rotation`. Kept: `write_pose`'s single store.
- Restore also calls `farming::on_kill` per vector entity: `Farming` is keyed by net id, so a
  GrowableEntity vector's 4006 leaked into master's new cap-cargo-crane#3884 (shuffle-only fail).
- After: `591 pass, 109 known, 242 skip, 0 fail`, plain and `RSF_VECTORS_SHUFFLE=7|3|11`
  (out/harness4/m5-*.log). Known = base 207 − harness4 73 − master 47 + 22 removed on both (H7).

## Bench leak fixed

`RSF_VECTORS_SHUFFLE=7` flagged CargoPlane.Initialize cap-airdrop#0: per-site rand streams (`rand::SimStreams`)
carried over between vectors. `scope::Before` snapshots and restores them.

## Left

- H9 (4): needs `Rust.Water5.OceanSimulation.GetHeight` records in the heli capture and a bench loader into
  `heli::water::WaveHeights` (GetHeight is no direct callee, so `calls` doesn't carry it): a probes-gen extra
  probe + rsf-vectors keeping nested records of named fns. ~half a day.
- Secondary (not started): recapture repair, quarry, cctv, turrets, doors with the regenerated tomls (ret,
  invokes). Script: scratchpad `harness4/cap.sh <sys>…` → `out/harness4/vec-<sys>` (run name `server-<sys>`),
  clone `26139947-harness4` (not created yet), PORT 29720, TAP_BIN out/harness4/tap-bin; then replace
  `data/vectors/server/<sys>/` and re-key known.txt (seq ids change).
- heli/mod.rs is 305 lines (304 on master): split when next touched.
- Transient: a shared `out/physics/26139947/colliders5.door` briefly had RSFDOR02 magic during a run; the
  bench now loads colliders, so a bake in progress fails the vectors test ("no bench").

## Files read

crates/rsf-port/src/lib.rs (hit/port macro, `pushes`), probe/{record,trace,scope,arg}.rs (ent = first
Entity param at flush), vector/{mod,scope,fields,part,callees}.rs, events/heli/{mod.rs:218-283 server_init/
with_heli, flight.rs:44 write_pose, 147 terrain_pushback, guns.rs:74-150, water.rs, vector.rs},
entity/bounds.rs:19-63 (StoredRotation), vanilla PatrolHelicopterAI.cs:822-905, HelicopterTurret.cs:100-150.
