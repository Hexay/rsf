# exactness handover (2026-12-13)

Line: data/tracked/ items and payload≠, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).
Slot /srv/agents/work/rf-slot-exactness, branches exact-<topic>-<n>, push with plain tools/ship.sh.
payload≠ work list: out/exactness/payload/seed-511a72df6.tsv (nightly: out/nightly/<stamp>/payload.tsv). Columns:
entry, action, rpc key, first differing byte, vanilla byte, ours byte.

## Open, in order
1. **BatteringRam wheel and door physics** (client_batteringramupdate, 1,858 actions; tracked
   data/tracked/inv5-beartrap-s31.toml). Decision (coordinator): link stock PhysX through rsf-physx, never hand-port it.
   Time-box one day; stop and report if bit-exact isn't reachable. The exactness line owns the car pipeline files
   (the car-sim line isn't running). Vanilla: `UpdateClients` (BatteringRam.cs:943) sends `GetNetworkTime()`, steer,
   pedals byte, `DriveWheelVelocity` (`carPhysics.DriveWheelVelocity`: the mean of the drive wheels' angular velocity,
   CarPhysics.cs:756–780), fuel byte, `DoorAngle` (`doorPhysicsHinge.localEulerAngles.x`, BatteringRam.cs:224). Ours
   sends 0 and a fixed 90 (vehicle/update.rs `Kind::BatteringRam`). Vanilla at rest still sends e.g. 0.788 and 87.84.
   Three pieces:
   1. The ram body and its 6 WheelColliders in the PhysX scene with its CarPhysics FixedUpdate: extend
      item_physics/physx/cars.rs + car_shapes.rs (modular cars today), server env vehicle/car_px*.rs, model
      rsf-vehicle car_physics*.rs / car_tyres.rs, PxVehicleNoDrive in crates/rsf-physx/src/vehicle.rs (cpp/vehicle.cpp).
      Read research/vehicles/wheelcollider.md first (Unity's WheelCollider ↔ PxVehicle mapping, query filter, the
      ≤ 512 ulp sticky-tyre/susp-limit residual) and the `car-spike` bin (crates/rsf-physx/src/bin/car_spike/).
   2. The door: Unity's HingeJoint as a stock PhysX joint on the ram body; read back the hinge's local euler x.
   3. The ram's WheelCollider and hinge settings from truth data (carbodies.json's wheel entries are the cars'; the
      ram and its hinge need dumping with tools/truth if absent).
   Check with vehicles-ramupdate, vehicles2-ramleave, inv5-beartrap-s31, deaths4-sleeperwound-s23, sja3-npcshots-s25.
2. **Ballista aim ulps**: clocks5-hunt-s4-tt has 9 client_receiveaimdir diffs on BallistaGun sends (13-byte args,
   1–3 ulps on x/z), likely the open "Ballista ClampPitch 1-ulp lift step" (vecport2's AB-Evidence). Not traced.
3. **Other load draw sites** (det): MetabolismAttribute.Reset 52, PuzzleReset.ResetTimer 50 (vanilla's at -2.6 s,
   before the map entities), IOEntity.Init 21, BasePlayer.RefreshColliderSize 8, BuoyancyPoint.Start 6,
   NPCPlayer.ServerInit 4, load-time ticks (JunkPileWater 8, ServerFall 4). Same shape as privilege/decay_load.rs.
4. **Re-pin** (last, one heavy job, gate queue quiet): tools/det-repin.sh on out/coord/repin-next.txt under a new tag.
5. Waiting on the oracle line: the tap records `Time.fixedTime` in `clk` + recapture (approved). Then drop the
   TODO(exact) in persist/clocks.rs `fixed_time` and the grid-phase known.txt entries (passive-gather BaseVehicle.Save
   ×3, auto-emit-ready BaseEntity.HasFlag autoprobe#2858285).

Handed to other lines: updateditemcontainer and client_recievelocalrelationships (translator line; the top field is
the container `temperature` @13–15 = the player's `currentTemperature`, not Item serialization; @7/@9 are container
uids < 2^16 that `payload::rewrite` skips); per-entity payload pairing (gate line).

## Findings this session
- **client_receiveaimdir** (exact-aimdir-1, queued; data/tracked/building-demolish-s1.toml): in captures without ClockTap
  turret records (`clock_ticks.recorded` false, e.g. building-demolish-s1, clocks-s5) every turret's aim differs
  from its first send, per turret on the same net ids (1246: vanilla 0.8981, ours 0.9104; 1677: 0.8241 vs 0.2768).
  The window opens mid-sweep; the save carries neither `targetAimDir` nor `nextIdleAimTime`, and IdleTick's
  `Random.Range` draws are unpinned. Not a port bug: clocks5-hunt-s4-tt (turret ticks recorded) has 1 turret diff
  in ~1,200 sends. Fix = recapture with ClockTap.
- **exact-payload-1** (queued): updatehackprogress — a crate loaded mid-hack lost vanilla's runs in the save gap
  (loot/hackable.rs `gap_runs`); drops-backpack-s21 292 → 142, combat2-eats-s18 276 → 163. PlayerTeam sends the pooled
  empty `joinKey` (Rust.Data PlayerTeam.cs:615). Tracked: teamLifetime (vines-descend-s11, realtime ~2 ms off).
- **Landed**: exact-horseground-1 (horse_ground.rs, clans-roles-s18 payload≠ 103 → 91), exact-cranetime-1
  (MagnetCrane `crane.time` FixedTime), exact-traintime-1 (GetNetworkTime inside a fixed step is that step; BaseVehicle
  `baseEntity.time` is FixedTime; vanilla's grid phase is k/16+1/32 in r2 and autoprobe, uncaptured),
  exact-decayload-1 (391 DecayEntity.ServerInit load draws), exact-horselive-1.

## Tools, scripts, logs (all under out/exactness/, untracked)
- Payload bytes: no committed dump. Locally add an `eprintln!` in tools/replay/src/payload.rs `first_diff` after
  `offset` (gated on an env var, printing `v.entity`/`o.entity` and both args' hex); the output lands in
  out/regress/<entry>/last-<slot>-<pid>.log, not the regress stdout. Vanilla's raw packets: out/regress/<entry>/tap.jsonl,
  ours': <run dir>/ours.jsonl (RPCMessage raw: type byte, entity u64 LE, name id u32, args; aimdir name id 82279c63).
- Scripts: pbfields.py / pbdiff.py (generic protobuf fields / diff), savdecay.py (a .sav's records in file order),
  horse73.py / upd.py (per-viewer snapshots around an action), differ-bisect.sh / differ-bisect2.sh (bisect by differ
  count), sheep.py / align.py (livestock SubFill draws).
- Logs: aim1/aim2 (aimdir triage), pay1/pay2 (payload triage, hack fix), build13–17 (traintime, crane, horse,
  payload proofs), det14 (det vehicle entries), ship6–10, vcheck12/14/15/17 (vector-check status.json baselines;
  diff two with a short python over `pass`/`fail` per fn).
