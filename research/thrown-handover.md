# fix-thrown handover (W4)

## Done (push 1, fix-thrown)
- Thrown TimedExplosives are PhysX bodies under `+rsf.physx 1` (docs/server/PHYSX.md, `physx/thrown.rs`,
  `Kind::Thrown`). Default build unchanged (all wiring `cfg(feature = "physx")`).
- rsf-physx `reports`: touch-found reports for shapes with filter word2 bit 0 (statics included), first
  contact point + normal (shape b → a), shape index per actor; `set_lock_flags`. Tests: `cargo test
  --manifest-path crates/rsf-physx/Cargo.toml --lib reports`.
- PhysX A/B (A = 641116c20+physx, B = b18b0db71+physx, `RSF_REGRESS_SERVER="+rsf.physx 1"`, out/thrown/pxab2):
  80 entries (car-sim px-entries + thrown/siege entries), 7 changed: attacked-fireball, clocks5-hunt-s1-tt,
  dropmove-holster-s3, gather8-auto-s8, gather8-reach-w1, siege-wire-s4, vehicles-gunpairing. Differ sum
  525 → 524 (clocks5 106→107, dropmove 63→60, reach-w1 34→35), state≠ unchanged.
  Thrown rest vs vanilla's recorded fall end (dpos, first rest): survey charges 0.013/0.071/0.054/0.062 m,
  firecrackers 0.338 m, flare 3.23 m; median 0.066 m (the stand-in had no rest metric: its pins replay
  vanilla's fall). Item rest medians: attacked-fireball 0.279→0.320 (firecracker in the pile), dropmove
  0.422→0.439, clocks5 0.0470→0.0463, rest same. Script: scratchpad thrown/pxrest.py `<abdir> <entries>`.

- Default full A/B (A = a3d4b5bbd, B = ef9458b23, out/thrown/ab-full3): 252 entries, 0 DIFF. (Against
  4be8a32e7 the only DIFFs were det-spawns' site line shift weapons/thrown.rs:291→293.)

## Open (TODO(exact) in physx/thrown.rs, kinds.rs)
- Constraints → lock flags (`constraints >> 1`) not read natively in UnityPlayer.so. Vtable offsets of
  PxRigidDynamic (setRigidDynamicLockFlags 0x238) don't match calls near the Rigidbody handlers
  (0x15af93c etc. are other objects); find Unity's Rigidbody::SetConstraints.
- Interpolated thrown bodies (m_Interpolate 1) send the step pose; flare/firecracker misses may be that.
- Flare rest 3.23 m off (gather8-auto-s8, flare.deployed 1693887801: mass 0.2, drag 0.01/0.05,
  ContinuousDynamic, interpolated): ours rests 3.1 m short in z, 0.1 m low. Guess: a long low-drag roll
  amplifies a first-bounce contact difference; next guess a missed static on its path. Check where
  ours leaves vanilla's recorded `thrown_bodies` track before changing anything.
- Hit body/car collider unknown (bone falls back to `closest`); stuck body's later same-step reports skipped;
  IgnoreCollision for refused sticks; two fixed steps per frame order.
- `Cells::part_bounds` (entity_actors.rs) indexes car-sim13's `placed_all` space (solids, then triggers) as
  the builders do; a trigger never resolves. Keep it in step if the builders' indexing changes.
- Recorder (DeployedRecorder) and NPC/loaded unparented explosives keep the sphere stand-in.

## Done (push 2, fix-rhib): dry boats as PhysX bodies
- `Kind::Boat` (`physx/boat.rs`, docs/server/PHYSX.md): BaseBoat.ServerInit makes a fresh unparented boat
  non-kinematic (BaseBoat.cs:129; SetToKinematic only from CargoShip/PlayerBoat/Tugboat, Server_Release
  undoes a dry dock). Out of water (`WaterFactor` 0) and with no recorded track it is components.json's
  Rigidbody (RHIB: mass 320, drag 1/1, ContinuousSpeculative, solver 6/1) + fieldposes `centerOfMass`.
  syncPosition tick once per fixed step (vanilla RHIB: 78 sends in 4.8 s). Children's actors released.
  A boat with a claimed `vehicle_tracks` pin follows it: simulating one (PT boat 32215 in thrown-rhib-s2)
  left it 7 m from where vanilla's players pushed it (+30 differ, 1 unmapped).
- Targeted check: thrown-rhib-s2 = pilot-s2-r2 re-pinned privately (store out/thrown/pin, toml
  out/thrown/pin/data/regress). PhysX A = 1032f10c6, B = 0f8c8a6cc: 82/775 differ and 367 state≠ both;
  the RHIB 32086 EntityPosition cause (vanilla 78, ours 0) is gone (ours 27). Rest dpos 0.93 m vs
  vanilla's last pose. Permanent entry (data/regress/thrown-rhib-s2.toml): default mode keeps the rhib and
  waterball EntityPosition sendcount-known rows (owner thrown).
- PhysX A/B (out/thrown/pxab3, 84 entries: pxab2's 80 + boat-spawning ones): 0 changed (no other entry
  has an untracked dry boat). Default full A/B (out/thrown/ab-full4): only det-spawns kill-site line
  shifts in net_position.rs; fixed by moving the new fns below, then 5 entries vs 1edd9cba0: 0 changed.

## Open (boat, TODO(exact) in physx/boat.rs)
- Vanilla's RHIB tumbles ~4.8 s after spawn (rises 1.2 m, yaws 50°); ours settles in ~0.6 s, 0.87 m off in x.
  Not its children: fix-boatkids adds them (direct children's library colliders), but only the drybox
  has one (fuel storage none; the seats' MeshColliders aren't in the library), rest 0.930→0.931 m.
  Likely cause: it spawned on the bots (ours: several forced to (642, 8.1, -588), inside its hull);
  vanilla's player capsules push it, our PhysX scene has no player actors. Needs players as kinematic
  actors (BasePlayer's capsule, layer 17): queued (main) after the ragdoll port, before waterball/flare;
  physx only, capsule pose from our player transform each step, vanilla's matrix; tell fix-car-sim first.
- Queue (main): boat child colliders → BasePlayer.Ragdoll / player_temp_ragdoll (RidableHorse.RagdollAllRiders:
  temp ragdoll, EnsureDismounted, AttemptMount, Ragdolling flag, SendNetworkUpdateImmediate; 6 entries:
  ids3-spoil, mount-dpvshallow, parent-balloon, social2-demolish-s30, vehicles4-helispawn-s27,
  worlditem-spoil; other callers Bike, Catapult, SwingSeat, ItemModProjectileRagdoll,
  PhysicsTumblingEntity; mount/flags/snapshot first with pinned poses, BaseRagdoll sim under physx;
  research/snapqueue-handover.md 4b) → flare.
- Thrown waterball (thrown-rhib-s2 32018): vanilla sends 54 EntityPosition, ours none (sendcount-known
  row, owner thrown). Next after the child colliders.
- Buoyancy: boats in water, loaded boats and RHIB.Server_Release stay kinematic actors.
- Unity's centerOfMass setter taken as rsf-physx compute_mass 2 (inertia from the implicit fit).
- Vehicle tracks claim within 1 m of spawn; vanilla's first recorded RHIB pose is 1.37 m from the spawn
  command's position (depenetration before the first snapshot), so default mode misses 32086's track.
