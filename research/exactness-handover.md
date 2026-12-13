# exactness handover (2026-12-12)

Line: data/tracked/ items, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).

## exact-horseground-1 (this push)
- vehicle/engine/horse_ground.rs: RidableHorse.UpdateGroundNormal's samples (fieldposes `groundSampleOffsets`, a 1.2 m
  GamePhysics.Trace down from 1 m over each, mask 1503731969) for a horse without the world check's pins: `isGrounded`,
  `normalVariation`, last-sample hit. client_horseupdate's last byte was 0 there.
- clans-roles-s18 payload≠ 103 → 91 (client_horseupdate 16 → 1); differ 47, vehicles2-horseupdate (its 27
  client_horseupdate diffs sit at offset 2, another field), vehicles3-horsedecay, det-vehicle-horse unchanged.

## exact-cranetime-1 (queued, on exact-traintime-1)
- MagnetCrane.Save's `crane.time` came from vehicle/crane_params.rs `save` (it rebuilds the crane message after
  `stamp_times`) as `Time.time`; now `persist::clocks::fixed_time`. autoprobe#2858285: 16.41474 → 16.375, vanilla
  16.40625: only the uncaptured grid phase left (known.txt reason updated). The tap's `Time.fixedTime` in `clk` +
  recapture is approved and with the oracle line; keep the TODO(exact) until then.

## exact-traintime-1 (queued): save-time FixedTime (trains, cranes, vehicles)
- Vanilla `GetNetworkTime(in cachedTime)` is BaseVehicle's `FixedTime` (BaseVehicle.cs:487); base is `Time`
  (BaseNetworkable.cs:537). Used by BaseEntity.Save `baseEntity.time`, TrainCar/MagnetCrane/Bike/BatteringRam.
- Wire fix: `baseEntity.time` of a BaseVehicle now saves FixedTime (was `Time.time`). entity/save.rs.
- vecport3's floor was right outside FixedUpdate but wrong inside it: there `fixedTime` = `Time.time`, which can sit
  on the grid's other half (autoprobe#21151474/#21159469: dt 1/16, time 66.90625). `persist::clocks::fixed_time` now
  returns the running step (`FixedSteps.now`); the vector bench sets it for a vector recorded with
  `deltaTime == fixedDeltaTime` (vector/scope.rs). TrainEngine.get_LightsAreOn: 2/2 pass.
- Not fixable on the bench: vanilla's fixed grid phase. Both captures (r2 passive-gather, autoprobe) sit on
  k/16 + 1/32; ours' clock is phase 0. Every Update-frame vehicle/train save vector is off by exactly 1/32
  (passive-gather BaseVehicle.Save ×8, RidableHorse.SaveContainer ×2, autoprobe get_PositionTickRate ×2). Fix = the
  tap records `Time.fixedTime` in `clk` (recapture); a guessed 1/32 would be a heuristic. TODO(exact) in
  persist/clocks.rs. The 3 known.txt entries stay, reason updated.
- Proof: emit vectors (passive-gather, auto-emit-ready, out/binds/iso2), vehicles-ramupdate 81 / vehicles2-ramleave 17
  (at pins), det-vehicle-{drive,horse,wear,crash} and det-q-mount PASS (q-mount prefix 32/3201 unchanged), clippy,
  vector-check (no fn lost).

## Landed earlier
- exact-decayload-1 (08a60b852): all 391 DecayEntity.ServerInit load draws pinned; the 30 "unmatched" were the kept
  map entities (sirens/alarms) that SaveRestore.Load spawns before the records. No missing entity.
- exact-horselive-1: clans-roles-s18 unquarantined, differ 50 → 47.

## Open
- payload≠ (top priority): out/exactness/payload/seed-511a72df6.tsv, by RPC.
- Other load draw sites, same shape: MetabolismAttribute.Reset 52, PuzzleReset.ResetTimer 50 (vanilla's come at
  -2.6 s, before the map entities), IOEntity.Init 21, BasePlayer.RefreshColliderSize 8, BuoyancyPoint.Start 6,
  NPCPlayer.ServerInit 4, load-time ticks (JunkPileWater 8, ServerFall 4).
- Re-pin fix-repin-20261212b: redo with tools/det-repin.sh on out/coord/repin-next.txt under a new tag, gate queue quiet.
- Ballista ClampPitch 1-ulp lift step (vecport2's AB-Evidence): not traced.

## Scripts (out/exactness/, untracked; usage in each docstring)
- sheep.py, align.py: livestock SubFill draws vs vanilla.
- differ-bisect.sh / differ-bisect2.sh: bisect by differ count over archived / replay-at binaries.
- horse73.py, upd.py, pbfields.py, pbdiff.py: per-viewer snapshots around an action, generic protobuf field diff.
- savdecay.py: a .sav's records in file order (uid, prefab, parent, has decayEntity).
