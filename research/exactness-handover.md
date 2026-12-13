# exactness handover (2026-12-13, exact-solver-3)

Line: data/tracked/ items and payload≠, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).
Slot /srv/agents/work/rf-slot-exactness, branches exact-<topic>-<n>, push with plain tools/ship.sh.
payload≠ list: out/nightly/<stamp>/payload.tsv (entry, action, rpc key, first differing byte, vanilla, ours).

## This push (exact-solver-3: car-land recapture + solver dump diff, main's OK)
- Cause found: `rsfpx_set_body2world` wrote Scb's mBufferedBody2World (NpRigidDynamic+0x140), never the
  PxsBodyCore the solver reads, so the core kept setGlobalPose's rounding. Now via Scb::Body::setBody2World.
  Wire-relevant: server cars loaded from a save (item_physics/physx/cars.rs) seed through it.
- car-land (carland-2, 186 car steps): copies 0 93 → 112, copies 3 121 → 171, union 184/185 (step 80, 1 ulp,
  batch layout). research/vehicles/wheelcollider.md § Solver vs UnityPlayer, "Found".
- New: tools/unity-native/solverdump.c + tools/tap/src/SolverDumpTap.cs (`RSF_TAP_SOLVER_DUMP`).
- Landed before: exact-solver-2 (batching, build ruled out), exact-payload-2.

## Open, in order
1. **Ram physics** (tracked inv5-beartrap-s31): not started in code. The 1D-constraint blocker is gone
   (above). Needed: rsf-physx joints (none today; physxextensions is compiled), Unity HingeJoint → PxD6/PxRevolute
   mapping (UnityPlayer links both; not traced), ram + hinge truth (no carbodies.json entry, no HingeJoint in
   components.json; door Rigidbody is kinematic in the prefab, VehicleFixedUpdate copies the body's isKinematic).
   Reproducible in principle only for rams spawned in the window (inv5-beartrap-s31 434, deaths4-sleeperwound-s23
   345, combat3-metabolism-s2 135, vehicles-ramupdate 126, proj-water-s4 52 actions); awake-at-load rams
   (sja3-npcshots-s25 220, clocks3-loot-w7 54, inv3-lifestory-s14 53) are not (save has pose only).
2. **Ram send time @1** (tracked vehicles2-ramleave, 629 actions): FixedTime at a pinned run placed from packet
   time; needs frame clock records (oracle recapture). Not a port fix.
3. **Ballista aim ulps** (clocks5-hunt-s4-tt, 9 aimdir diffs): a later ClampPitch lift step from a 1-ulp sphere-cast
   hit y (vecport2 d4f6569ae message); physics query, not traced.
4. **Load draw sites** (det): MetabolismAttribute.Reset 52, PuzzleReset.ResetTimer 50, IOEntity.Init 21,
   BasePlayer.RefreshColliderSize 8, BuoyancyPoint.Start 6, NPCPlayer.ServerInit 4, JunkPileWater 8, ServerFall 4.
   Same shape as privilege/decay_load.rs.
5. **Re-pin** (last, quiet gate): tools/det-repin.sh on out/coord/repin-next.txt under a new tag.
6. Waiting on the oracle recapture (`clk` Time.fixedTime): drop persist/clocks.rs `fixed_time` TODO(exact) and the
   grid-phase known.txt entries; aimdir (data/tracked/building-demolish-s1.toml) closes with ClockTap turret records.

## Tools (out/exactness/, untracked)
- solver/: carland.sh <tag> (vanilla car-land capture with the solver dump, under the vanilla lock),
  dumpdiff.py (Unity vs ours dump, per step), urun.sh (car-spike with uexec patches; addresses move per our build, take them from `nm`),
  variants.sh (per-step exact sets across path/seed variants), active.py (cars with active vehicle rows per frame),
  findfn.py / fpseq.py / vtables.py (locate and diff our PhysX functions in UnityPlayer's disassembly).
- ram/ramseries.py (per-ram CLIENT_BatteringRamUpdate series from tap/ours jsonl; name id 39cff41e, 18-byte args),
  ram/ramsave.py (a .sav's BatteringRam records), ram/ramtimes.py (ours vs vanilla send times).
- pbfields.py / pbdiff.py, savdecay.py, horse73.py / upd.py, differ-bisect*.sh, sheep.py / align.py.
- Logs: pay3–pay5 (hack gap triage and proof), earlier aim1/2, pay1/2, build13–17, ship6–10.
