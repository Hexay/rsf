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
  Not the bots under it: layers.json collides[17] (Player (Server)) is only layers 3, 6, 7 and Trigger,
  so vanilla's player capsules (kinematic awake, static asleep) touch no body. Open: TriggerPlayerForce/
  vehicle_pushes, the seat MeshColliders.
- Players as PhysX actors: deferred, not dropped (main). They have no contacts, but each player and sleeper capsule
  takes a RigidSim ID from the shared LIFO pool and shifts later pair order, so unforced rid matching needs them.
  When that's the blocker: first check a capture with recorded rids that player actors take IDs in vanilla
  (if they don't, drop it with that evidence), then rebuild players.rs (draft: a capsule per player via
  colliders::player_capsule, kinematic awake / static asleep, net id order, synced after sync_entities).
  fix-car-sim's notes if actors return: Reserved7 cars join asleep (cars.rs saved_asleep); wheel raycasts
  use s.collides[wheel layer]; follow_transforms wakes a car whose Transform changes.
- Queue (main): flare's sub + PT boat only. combat3-groundwatch-s40 (overlap order) moved to fix-truth-extract.

## Done (push 6, fix-flare): Buoyancy + boat drag under physx
- physx/water_volumes.rs (stale-OBB WaterVolume grid: OnEnable pose, TestBurst ignores waterEnabled),
  buoyancy_cycle.rs (Buoyancy.DoCycleBatched mainland batch), buoyancy_defs.rs (buoyancy.json, Start
  offsets, MotorRowboat.UpdateDrag + buoyancyScale, riderless sub highDrag). State on `Scene.buoyancy`.
- Checks: out/thrown/dragcheck.py ANSWERS TAG (UpdateDrag vs oracle writes, ≤7e-8 on 40 steps);
  out/thrown/subframe.py (sub ServerOnly/Buoyancy = root frame); out/thrown/poolvol.py (stale OBB).
- Default full A/B (A = bcdf8b9d9, B = 2fae03baa, out/thrown/ab-full6): 263 entries, 0 changed.
- Physx: thrown-rhib-s2 differ 66→76 (47836a05f, boats simulated) →84 (vanilla drag), state≠ 348→395;
  cause is the PT boat step-2 gap. Physx 82-entry A/B bcdf8b9d9 vs HEAD: out/thrown/pxab7. out/thrown/triagediff.py A_REPORT B_REPORT diffs two runs' triage.
- Open TODO(exact): waves, shore flow, deep-water raycasts, deep sea, Sleep/dying sink, Kayak Low priority,
  volume order within a grid cell, non-root Buoyancy frames other than SubmarineDuo.
- Next (new branch from master): PT boat step-2 gap. Align spawns first: live-rhib.script spawns the PT boat
  at the replay's (-37.33, 15.05, 304.92) but live2-rhib.answers starts at (-39.68, 15.25, 304.49); find why.
  fix-car-sim is making rsf_physx::Shape into Shape<'a> (`Shape::mesh(&verts, &tris)`), with `Built::shapes()` replacing
  `.shapes`: don't store Shapes or read `Built.shapes` in new code; keep the buffers' owner, build on demand.

## In progress (fix-subdepen, from fix-flare): sub depenetration
- Vanilla is not reproducible here: live2 vs live3 of out/thrown/oracle/live-sub.script (same poses, static
  mortar/pool) give step-1 v (-0.38, 0.46, 0.01) vs (0.006, 0.002, 0.044); BuoyancyPoint offsets (Random
  state) differ, force 8766 vs 8477 N, and the sub starts 1.02 m deep in the pool walls. The session is a
  third outcome (0 then 2 mm). So gather8-auto-s8 and thrown-rhib-s2 are tripwires, not targets (main).
- Det proof: `drop-spike out/thrown/oracle/subpool.answers --map out/m2-26139947-2000/proceduralmap.2000.2026.289.map`
  (the oracle ran on 2000/2026; the default map panics in check::terrain). Bodies now take convex
  MeshColliders (replay::BodyShapes). for_case's dedup dropped the pool's Pool_Collider/Metal_Collider
  (layer 8; they share Wood_Collider's transform); fixed. Then step-1 contacts match: 53/53 points
  within 1e-4 m, same normals and separations (`RSF_CT_FLAT=1 RSF_PX_CONTACTS=1 … --contacts`).
  Impulses differ and the step-1 pose is off by 0.18 m: the solver sees a different pair order (vanilla:
  static B, terrain, A, C, each split per sub shape). `--vanilla-ids` doesn't change it. Next: pair/constraint order.
- Order rule (main): docs/physics/PHYSICS.md line; --vanilla-ids removed. physx/ids.rs (forced rids) is a
  legacy wall-clock exception, off under Lockstep; replacing it is ours, after the det sub scenario.
- Physx tripwire (fix-flare's 10 accepts, A 595d7b1a3 / B cad3fe7be): 0 changed (out/thrown/tripwire-ab.sh).
- Det-entry A/B of the Lockstep gate: run once fix-det lands, report then.
- fix-det's vehicle-sub has no sub (teleports only). Record our own det sub scenario after fix-det lands
  (data/det/corpus.txt + <name>.scenario.txt, `tools/locked.sh vanilla tools/det-corpus.sh <name>`).
- LiveSpawn logs `off` (randomOffset bits) per wp line. RSF_DIAG_BUOY_OFFSETS is a local diagnostic only.

## Earlier notes (fix-flare)
- Flare 3.2 m: not the roll (ours rests within 0.11 m of vanilla's pre-push pose). At t+11.1 s a console
  `entity.spawn SubmarineDuo.entity` (300.98, 2.46, 319.18) lands on it; vanilla's dynamic sub flings it 3 m +z.
- Ported (main approved): physx/boat.rs admits dry root BaseSubmarine (centreOfMassTransform CoM); a held
  boat/sub's track pins are reference only (`boat::reference`, physx-boat lines). Kinematic-target and
  step-ahead variants were reverted (placement guesses).
- Open: our sub depenetrates violently from step 1 (vanilla: 2 mm first step); flare now 4.36 m (-x).
  Grid 0.036 s off vanilla's: merge fix-car-sim18 (e789c77ab) when it lands, re-measure.
- Both cases are a console-spawned vehicle overlapping bodies: sub 34498 into pool 34493 meshes (L8/L21,
  sep -1.0) + mortar 34491 + terrain; RHIB 32266 into PT boat 32215 (sep -1.09) + recycler, biofuel
  generator, smart alarm, woodbox. PT boat step 1 matches vanilla to 3 cm, then ours 0.45 m/step vs 0.24.
- Contact trace: `RSF_PX_CONTACTS=1 RSF_PX_TRACE_UIDS=a,b` (physx/contact_trace.rs; positive actor ids
  of other dynamics print as "map/terrain"). Oracle cases out/thrown/oracle/{subpool,rhibpt}.cases
  (DropPile props: `+ -1 entity:` without a Rigidbody); summary `python3 out/thrown/ctsum.py ANSWERS N`.
- Parked (main: no chasing): gather8's session sub moves 0 then 2 mm on its first sends; no fresh vanilla
  boot (isolated or live) reproduces it.
- Live oracle (tools/truth/src/LiveSpawn.cs, `ORACLE=live tools/physics-oracle.sh SCRIPT ANSWERS`;
  scripts out/thrown/oracle/live-{sub,rhib}.script): no sleep/kinematic at spawn; Buoyancy pushes the
  "dry" sub (8.5 kN step 1, submerged 0.67); MotorRowboat.UpdateDrag sets angularDamping per step. It is
  the step-by-step reference for the Buoyancy port (main approved), not the session.
- Oracle result: isolated vanilla's step-1 contacts = ours (same seps), and isolated vanilla also jumps
  (sub y +0.39). Vanilla's live session does not, so the session differs from Script-mode Simulate
  (FixedUpdate scripts? spawn timing?). drop-spike can't build convex-mesh bodies yet, so ours vs
  oracle in isolation is unmeasured.
  Tools: `target/release/rsf-physics list --library … --prefix … --detail`; out/thrown/track.py TAP UID;
  out/thrown/entpose.py TAP UID… (first snapshot pose); drop-spike: crates/rsf-physx/target/release.

## Done (push 5, fix-waterball): waterball flight sends (liquid/throw.rs)
- WaterBall is `syncPosition`: spawn starts its position tick (`start_synced`); `throw::fly` moves it each
  fixed step along the swept path (`Landing` now carries pose, velocity, flying), stopping at the hit point.
- thrown-rhib-s2 32018: ours 10 EntityPosition per connection (60 over 6) vs vanilla's 54 total; the
  sendcount-known row is deleted. Full default A/B (A=5cf938740, out/thrown/wbab1): 263 entries, 8 changed
  (all have waterballs), differ counts unchanged on all 8; det-twice 0 of 8 (out/thrown/wbdet). After merging
  e7940aa23: A/B on waves 25-27's changed entries + those 8 (64; out/thrown/wbab2, wbab3 re-ran 6 gather8
  timeouts from memory thrash): the same 8 changed.
- Open: ours destroys ~0.06 s after vanilla (landing on the step after the swept hit?); no drag or
  collider radius in the sweep (point).

## Done (push 4, fix-ragdoll): temp ragdolls (vehicle/ragdoll.rs, tools/replay ragdoll_tracks.rs)
- `entid kill <horse>` → RidableHorse.AdminKill → RagdollAllRiders → BasePlayer.Ragdoll: player_temp_ragdoll
  (TempRagdoll in its spawn bundle: parent, mountPose from the old seat, the 10 s stop), EnsureDismounted,
  mount, Ragdolling, immediate update; OnPlayerDismounted/StopRagdolling kill; BaseRagdoll refuses
  RPC_WantsDismount. Replay: its vehicle_tracks track (now tracked) adds `joints` (RPCSyncJoints resent at
  vanilla's times; snapshot joints for Save), `ends` (its EntityDestroy = StopRagdolling), `spawn_rot`
  (with `spawn`: the root-bone pose RemoveRootBoneOffset gives).
- The 6 entries all improved: mount-dpvshallow 30→22 differ, worlditem-spoil 25→19, ids3-spoil 39→31,
  parent-balloon 35→28, social2-demolish-s30 30→27, vehicles4-helispawn-s27 53→44.

## Open (ragdoll)
- Not ported: the Ragdoll sim (simOnServer; physx later), the other Ragdoll callers (Bike, Catapult's
  passenger, SwingSeat, ItemModProjectileRagdoll, PhysicsTumblingEntity, ConVar.Player.ragdoll*),
  RidableHorse's own triggers (air time, slide, OnDied), dieOnImpact/flail/fall damage, AdjustForClipping.
- The rider sits at the prefab's static pelvis anchor, not the pinned joints' pelvis.
- Unpinned the joints are empty and the ragdoll stays at the player's feet (no root-bone offset).
- Buoyancy: boats in water, loaded boats and RHIB.Server_Release stay kinematic actors.
- Unity's centerOfMass setter taken as rsf-physx compute_mass 2 (inertia from the implicit fit).
- Vehicle tracks claim within 1 m of spawn; vanilla's first recorded RHIB pose is 1.37 m from the spawn
  command's position (depenetration before the first snapshot), so default mode misses 32086's track.
