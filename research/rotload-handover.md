# fix-rotload handover (2026-12-10)

Task (main): det-q-io-small's static rotation rows (178 in the det-q-io-small grouping; door, ore,
barrel, tree, cctv, switch `baseEntity.rot.*`, 2 ulps to ~3.7M ulps near zero).

## Mechanism

- Vanilla: SaveRestore.Load creates the entity, BaseEntity.Load sets
  `transform.localRotation = Quaternion.Euler(rot)`; the Transform keeps it store-normalised, and
  Save writes `localEulerAngles`. So a loaded-then-saved record's angles are
  `euler_angles(store(euler(rot)))`, not `rot`.
- `unity::euler_angles(unity::transform::store(unity::euler(v)))` reproduced vanilla's saved bits
  on 8/8 sample rows (7/8 without `store`).
- Ours kept the record's angles in `Transform.rotation`, and `entity/save.rs` writes `tf.rotation`.

## Change

- crates/rsf-server/src/entity/saved.rs `load_rotation` (port: BaseEntity.Load): sets
  `Transform.rotation` to that round trip, from `entity::saved::load`'s loop after `spawn_record`.
  Save-file loads only: vector records (`persist::load::spawn_records`) already carry vanilla's
  angles, and a second round trip isn't idempotent. Roots and children alike (vanilla does both).
- crates/rsf-server/src/entity/bounds.rs `RestoredEuler { raw, euler }`: `held_rotation` /
  `instantiate_rotation` key on `euler == t.rotation` and still build from `raw`, so physics
  inputs are unchanged.

## Proof

`tools/ship.sh --det` (every det entry vs the wave base; AB-Entries trailer). Expect the static
rotation rows to drop in each det entry. Possible side movers: animal/livestock/NPC restores that
compute `euler(tf.rotation)` after load now see the round-tripped angles (ulps).

## Open

- Submarine rigidbody quaternion non-unit (fix-thrown): Unity's transform → PhysX actor pose, a
  different step; not covered here. Probes: rf-thrown/out/det/scen/vehicle-subpool-probes.
