# exactness handover (2026-12-13, exact-ram-3)

Line: data/tracked/ items and payload≠, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).
Slot /srv/agents/work/rf-slot-exactness, branches exact-<topic>-<n>, push with plain tools/ship.sh.
payload≠ list: out/nightly/<stamp>/payload.tsv (entry, action, rpc key, first differing byte, vanilla, ours).

## This push (exact-rt-1: the routed "in-frame realtime" family is four causes)
- relationships timeSinceSeen (clocks5-hunt-s1-tt): in-frame realtime; capture-limited (tracked cause). Tap
  `send_seen` record added (SeenClockTap); the replay/server consumer is not written yet.
- sethostilelength (gather8-auto-s6): TimeEx.currentTimestamp = UTC ms wall clock, not realtime; unfixed.
- respawn info secondsAlive (deaths3-prevlives-s3): a terrain-kill life ended one frame short. Fixed:
  life_story::credit_finalized before antihack's suicide. Verified: no secondsAlive diff left; payload≠ rows
  remain on metersWalked (.101), a separate movement/estimatedSpeed cause.
- OnDied: a recached blow's lastDamage = the hit's majority type (death_suicide kept), death_fall stat.
- egg dataFloat (combat-kill-s3): unrecorded spoil budget; capture-limited (data/tracked/combat-kill-s3.toml).
- Tools: out/exactness/rt/rpcvals.py (per-RPC field diff, vanilla vs ours' newest run), relnow.py, inframe.py.

## Earlier (exact-ram-6: ram parked; docs + data/tracked/ram-physics.toml only)
- Main (2026-12-13): ram parked. Plan items 1–5, stand-in design and conditions, live-entry reasons:
  wheelcollider.md § Ram server plan; row split (733 physics / 359 send time) in data/tracked/ram-physics.toml.
- Next: the in-frame realtime family (§ Open 0).

## Earlier (exact-ram-5: per-entity cids tap; no server change, no wire change)
- tools/tap/src/ConstraintIdsTap.cs: cids.txt after each instantiate / scene move / activation / CreateEntity /
  Spawn / DoServerDestroy and CarShapesTap's car+ram events. Capture out/exactness/ramland-6; findings in
  wheelcollider.md § Solve order (trike + 2 horses + build-twice + re-inserts decide the ram's ids).
- Main (2026-12-13): stand-ins approved: driven only by our ported entity events (activation, re-insert, sleep
  wheel-disable, destroy), never captured ids or a per-entity table; one module, one doc comment (they mirror
  unsimulated rides' constraint lifecycle; real simulation replaces them); build-twice stays TODO(exact) with the
  evidence line. Order: ram wiring first, then stand-ins; det ram-land ids must match without seeding. Live entries:
  one-time seed at load from the cids line approved. Scope estimate sent to main (3–4 days; live entries
  capture-limited: awake-at-load rams, save has pose only).

## Earlier (exact-ram-4: constraint-id tap; no server change, no wire change)
- rsf-physx `World::constraints` / `constraint_pool` (cpp/constraint_ids.cpp), `drop-spike --constraint-layout`;
  tap RSF_TAP_CONSTRAINT_IDS=1 writes `cids` lines (PxIds.Constraints, walk checked by ConstraintSim::mCore).
- Capture out/exactness/ramland-4 (solver/ramland.sh 4): vanilla's ids in wheelcollider.md § Solve order.
- Main's go (2026-12-13, one-day box): tap → port the create/free order → check ids; each ship reports payload≠
  on vehicles-ramupdate, inv5-beartrap-s31, deaths4-sleeperwound-s23, combat3-metabolism-s2, proj-water-s4
  (nightly 20261213-023010 batteringramupdate rows: 126 434 345 135 52; first byte 1 = time, 9/10 = wheel vel, 14 = door).
- Next: wire the ram (+door vehicle, D6 joint) into physx/cars.rs in Unity's create order; compare `cids`.

## Earlier (exact-ram-3: car-spike SPIKE_WORLD + sleep flags, ram 174/174; spike only, no wire change)
## Earlier (exact-ram-1/2: ram spike tooling, SPIKE_RECYCLE)
- rsf-physx joints: `World::d6_joint` (cpp/joints.cpp, src/joints.rs) builds a stock PxD6Joint from Unity's
  mLocalPose + raw D6JointData words; mRecomputeMotion forced (Unity's live mask words are stale).
  Unity HingeJoint = PxD6Joint (UnityPlayer dispatcher 15b7f50, jump table 0x32d5d8: 0 Fixed, 2 Revolute, 6 D6).
- Truth: VehicleBodyDump covers BatteringRam, its `hinges` and child `live.bodies`.
- Tap: CarShapesTap dumps ram + door (door id = ram id + 1e12), RamJointTap.cs dumps `joint d6`/`jobj`/`jcon`
  per ram step (memory scan for the D6 vtable; the "revolute" hit is a false positive).
- Scenario data/scenarios/ram-land.txt; car-spike `--door <id> <actor>` (car_spike/rig.rs) runs ram+door+hinge.
- Result: 13/174 steps exact on both bodies; free fall exact; first divergence step 5 (first ground contact).

## Ram: spike exact, server wiring next (item 1)
- research/vehicles/wheelcollider.md § Solve order has the whole chain: solve order = constraint-id order (LIFO
  free list), the joint's 4-wide batch with the 3 boot-spawned world cars, CarPhysics' scripted Sleep().
- exact-ram-3 spike: SPIKE_RECYCLE=1 + SPIKE_WORLD (3 cars) + sleep flags: 174/174 velocity-exact, 165/174
  pose-exact (TODO(exact) in rig.rs: Unity's ram still moves in its Sleep() step). Run:
  out/exactness/solver/ramworld.sh <tag>.
- Main's decision: port the create/destroy order faithfully, never pin ids; a save-start window may seed the
  free list once at load only if the tap records it, else capture-limited in data/tracked; det starts fresh.
- ram-land is a fresh-server det scenario, so ids must come out of boot: the 3 cars' spawn + module rebuild
  history (carshapes `init`/`parent`/`load`/`refresh`/`added` at frame 27818) decides them. Unity's order is
  joint > 2572 > 2612 > 2596, which is not the spawn order (2572 2596 2612), so the rebuilds matter.
- Next: tap the Dy::Constraint index of each vehicle and joint at creation/free (RamJointTap/CarShapesTap), then
  compare with the ids our server's boot gives (physx/cars.rs `sync` removes + re-adds an actor on a shape change).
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
0. **In-frame realtime** (routed 2026-12-13): relationships timeSinceSeen +3.3 ms (clocks5-hunt-s1-tt),
   sethostilelength (gather8-auto-s6), onrespawninformation secondsAlive (deaths3-prevlives-s3), egg spoil
   dataFloat (combat-kill-s3). sim::clock::realtime is frame time + pinned skew: no in-frame advance.
1. **Ram physics** — parked (§ This push).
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
