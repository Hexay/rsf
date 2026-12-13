# exactness handover (2026-12-13, exact-ram-1)

Line: data/tracked/ items and payload≠, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).
Slot /srv/agents/work/rf-slot-exactness, branches exact-<topic>-<n>, push with plain tools/ship.sh.
payload≠ list: out/nightly/<stamp>/payload.tsv (entry, action, rpc key, first differing byte, vanilla, ours).

## This push (exact-ram-1: ram spike tooling, no server wiring, no wire change)
- rsf-physx joints: `World::d6_joint` (cpp/joints.cpp, src/joints.rs) builds a stock PxD6Joint from Unity's
  mLocalPose + raw D6JointData words; mRecomputeMotion forced (Unity's live mask words are stale).
  Unity HingeJoint = PxD6Joint (UnityPlayer dispatcher 15b7f50, jump table 0x32d5d8: 0 Fixed, 2 Revolute, 6 D6).
- Truth: VehicleBodyDump covers BatteringRam, its `hinges` and child `live.bodies`.
- Tap: CarShapesTap dumps ram + door (door id = ram id + 1e12), RamJointTap.cs dumps `joint d6`/`jobj`/`jcon`
  per ram step (memory scan for the D6 vtable; the "revolute" hit is a false positive).
- Scenario data/scenarios/ram-land.txt; car-spike `--door <id> <actor>` (car_spike/rig.rs) runs ram+door+hinge.
- Result: 13/174 steps exact on both bodies; free fall exact; first divergence step 5 (first ground contact).

## Ram: block order solved, batching next (item 1)
- Block order: the solver sorts constraints by Dy::Constraint::index descending; ids come from a LIFO free list,
  so Unity's ram (recycled ids) solves its vehicle blocks in reverse vs ours (fresh ids).
  research/vehicles/wheelcollider.md § Solve order. Island edge order / kinematic switches don't matter (tested).
- car-spike SPIKE_RECYCLE=1: 12 → 38/174 velocity-exact; steps 0–16 exact.
- Next: step 17 on, Unity batches the joint 4-wide (len 171) with 3 other world cars' 1D constraints (merged
  islands, carshapes marks 2612 2596 2572); put those cars in the spike scene (car-land batching, same shape).
- Server wiring then has to reproduce the scene's constraint create/free history for ids (design question for main).
- Unity contact friction is 0 at contact (ours 0.6 default); SPIKE_FRICTION="0 0 1" matches, no step gain alone.
- Unconfirmed: 4 convex ram colliders skipped by parse::shapes.
- Runner: out/exactness/solver/ramspike.sh <tag> [ENV=val] (solver addresses from nm). Raw repro (slot root):
  `target/release/car-spike $O/ramland-3/carshapes.txt 4665 77a4a0f27db0 --door 1000000004665 77a4a0f27c30 --b2w --b2a --shapes`
  with O=/srv/agents/work/rustframework/out/exactness. Add RSFDUMP_* env + LD_PRELOAD=$O/solver/dump/solverdump.so
  for our dump; Unity's is $O/ramland-3/solverdump.txt (Unity step k = the (k+1)-th `mark 4665` block).
- Grep the `step k -> k+1` lines; the summary tail can be lost at PhysX foundation teardown.
- Wire value once exact: ram actions in inv5-beartrap-s31 434, deaths4-sleeperwound-s23 345, combat3-metabolism-s2
  135, vehicles-ramupdate 126, proj-water-s4 52 (rams spawned in the window only; awake-at-load rams are not
  reproducible: save has pose only). Server wiring after the spike is exact.

## Open, in order
1. **Ram physics** — blocker above.
2. **Ram send time @1** (tracked vehicles2-ramleave, 629 actions): FixedTime at a pinned run placed from packet
   time; needs frame clock records (oracle recapture). Not a port fix.
3. **Ballista aim ulps** (clocks5-hunt-s4-tt, 9 aimdir diffs): rerun after exact-solver-3, not explained by the
   body2World fix; a 1-ulp sphere-cast hit y, physics query, not traced.
4. **Load draw sites** (det): MetabolismAttribute.Reset 52, PuzzleReset.ResetTimer 50, IOEntity.Init 21,
   BasePlayer.RefreshColliderSize 8, BuoyancyPoint.Start 6, NPCPlayer.ServerInit 4, JunkPileWater 8, ServerFall 4.
   Same shape as privilege/decay_load.rs.
5. **Re-pin** (last, quiet gate): tools/det-repin.sh on out/coord/repin-next.txt under a new tag.
6. Waiting on the oracle recapture (`clk` Time.fixedTime): drop persist/clocks.rs `fixed_time` TODO(exact) and the
   grid-phase known.txt entries; aimdir (data/tracked/building-demolish-s1.toml) closes with ClockTap turret records.

## Tools (out/exactness/, untracked)
- solver/: carland.sh / ramland.sh <tag> (vanilla capture with the solver dump, under the vanilla lock),
  dumpdiff.py (Unity vs ours dump, per step), urun.sh (car-spike with uexec patches; addresses move per our build,
  take them from `nm`), variants.sh, active.py, findfn.py / fpseq.py / vtables.py.
- ramland-1..3, truth-ram2 (ram truth with hinges), ramspike-*.txt, solver/dump/ram-ours*.txt.
- ram/ramseries.py, ram/ramsave.py, ram/ramtimes.py; pbfields.py / pbdiff.py, savdecay.py, differ-bisect*.sh.
- handover-solver3.md (previous handover).
