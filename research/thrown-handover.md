# fix-thrown handover (W4)

## Done (push 1, fix-thrown)
- Thrown TimedExplosives are PhysX bodies under `+rsf.physx 1` (docs/server/PHYSX.md, `physx/thrown.rs`,
  `Kind::Thrown`). Default build unchanged (all wiring `cfg(feature = "physx")`).
- rsf-physx `reports`: touch-found reports for shapes with filter word2 bit 0 (statics included), first
  contact point + normal (shape b → a), shape index per actor; `set_lock_flags`. Tests: `cargo test
  --manifest-path crates/rsf-physx/Cargo.toml --lib reports`.
- PhysX A/B (A = 67e09e84d+physx, B = b37fe1f13+physx, `RSF_REGRESS_SERVER="+rsf.physx 1"`, out/thrown/pxab):
  80 entries (car-sim px-entries + thrown/siege entries), 7 changed: attacked-fireball, clocks5-hunt-s1-tt,
  dropmove-holster-s3, gather8-auto-s8, gather8-reach-w1, siege-wire-s4, vehicles-gunpairing. Differ sum
  526 → 526 (clocks5 104→105, dropmove 63→61, reach-w1 34→35), state≠ unchanged.
  Thrown rest vs vanilla's recorded fall end (dpos): survey charges 0.013/0.071/0.054/0.062 m, firecrackers
  0.705 m, flare 3.23 m; median 0.066 m (the stand-in had no rest metric: its pins replay vanilla's fall).
  Item rest medians: attacked-fireball 0.318→0.321, dropmove 0.563→0.496, clocks5 0.0209→0.0212, rest same.
  Script: scratchpad thrown/pxrest.py `<abdir> <entries>`.

- Default full A/B (A = 4be8a32e7, B = 43e3c2f9a, out/thrown/ab-full2): 252 entries, 24 DIFF, every one only
  det-spawns `site` weapons/thrown.rs:291→293 (use_item_amount's kill, shifted by create's two new lines);
  ours.jsonl, saves, randlog, probes same, statediff 0.

## Open (TODO(exact) in physx/thrown.rs, kinds.rs)
- Constraints → lock flags (`constraints >> 1`) not read natively in UnityPlayer.so. Vtable offsets of
  PxRigidDynamic (setRigidDynamicLockFlags 0x238) don't match calls near the Rigidbody handlers
  (0x15af93c etc. are other objects); find Unity's Rigidbody::SetConstraints.
- Interpolated thrown bodies (m_Interpolate 1) send the step pose; flare/firecracker misses may be that.
- Hit body/car collider unknown (bone falls back to `closest`); stuck body's later same-step reports skipped;
  IgnoreCollision for refused sticks; two fixed steps per frame order.
- fix-car-sim13 (4dc9d989c) puts trigger shapes into `Actor::Statics`/kinematic compounds: after it lands,
  `Cells::part_bounds` (entity_actors.rs) must index `placed_all` and skip `part_actor` None like the builders.
- Recorder (DeployedRecorder) and NPC/loaded unparented explosives keep the sphere stand-in.

## Item 2 (RHIB 32086, pilot-s2-r2) — not started
- Vanilla: BaseBoat.ServerInit sets `rigidBody.isKinematic = false` (BaseBoat.cs:129); BaseVehicle
  SetToKinematic/SetToNonKinematic (BaseVehicle.cs:1412/1422) called from RHIB (Server_Release, dry dock),
  PlayerBoat, Tugboat, CargoShip. So boats are simulated unless parented; other root-Rigidbody prefabs keep
  their prefab m_IsKinematic. Port into entity_actors `kind()` (fix-car-sim's file: message main first).
