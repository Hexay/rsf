# exactness handover (2026-12-13, exact-payload-2)

Line: data/tracked/ items and payload≠, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).
Slot /srv/agents/work/rf-slot-exactness, branches exact-<topic>-<n>, push with plain tools/ship.sh.
payload≠ list: out/nightly/<stamp>/payload.tsv (entry, action, rpc key, first differing byte, vanilla, ours).

## This push (exact-payload-2, replaces failed exact-payload-1)
- loot/hackable.rs `snap_loaded`: vanilla's recorded gap runs (`gap_runs`, ticks after our load, up to the clock)
  minus ours' (`HackCrate::gap_done` + a pending run with no recorded run near it, which fires unpinned before
  vanilla's next and stands for the latest gap run). exact-payload-1 counted only vanilla's: +1 on mount-staletick,
  hang-spread-s29, deaths3-mountpickup-s33 (gate FAIL). Now drops-backpack-s21 292→142, combat2-eats-s18 276→163,
  hang-spread-s29 92→90, the three others unchanged. Saved hackSeconds checked per entry (window.sav field 245.1).
- vehicle/update.rs `ram_wheel_and_door`: a restored ram sends its saved driveWheelVel/doorAngle (BatteringRam.Save
  fields 4/8; equal to vanilla's constant sends while asleep). clocks3-loot-w8 147→124, inv5-weaponmod-s30 123→122.
- PlayerTeam pooled empty `joinKey` (teams/update.rs) carried over from exact-payload-1.

## Open, in order
1. **Ram physics** (tracked inv5-beartrap-s31): not started in code; blocked. Every hinge step and every resting
   wheel (sticky tyre) goes through PhysX's 1D-constraint path, where the car spike has an open ≤512-ulp residual
   with bit-equal constraint data (research/vehicles/wheelcollider.md § Open). Any ulp there changes the sent float.
   Also needed: rsf-physx joints (none today; physxextensions is compiled), Unity HingeJoint → PxD6/PxRevolute
   mapping (UnityPlayer links both; not traced), ram + hinge truth (no carbodies.json entry, no HingeJoint in
   components.json; door Rigidbody is kinematic in the prefab, VehicleFixedUpdate copies the body's isKinematic).
   Reproducible in principle only for rams spawned in the window (inv5-beartrap-s31 434, deaths4-sleeperwound-s23
   345, combat3-metabolism-s2 135, vehicles-ramupdate 126, proj-water-s4 52 actions); awake-at-load rams
   (sja3-npcshots-s25 220, clocks3-loot-w7 54, inv3-lifestory-s14 53) are not (save has pose only).
   Next if resumed: residual first, with `car-spike out/car-sim/hist17/car-land/carshapes.txt 4665 77bf844a5b60 --full`
   (check order in wheelcollider.md § Open), then UnityPlayer's HingeJoint creation.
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
- ram/ramseries.py (per-ram CLIENT_BatteringRamUpdate series from tap/ours jsonl; name id 39cff41e, 18-byte args),
  ram/ramsave.py (a .sav's BatteringRam records), ram/ramtimes.py (ours vs vanilla send times).
- pbfields.py / pbdiff.py, savdecay.py, horse73.py / upd.py, differ-bisect*.sh, sheep.py / align.py.
- Logs: pay3–pay5 (hack gap triage and proof), earlier aim1/2, pay1/2, build13–17, ship6–10.
