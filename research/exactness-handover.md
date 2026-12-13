# exactness handover (2026-12-13)

Line: data/tracked/ items and payload≠, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).
Work list: out/exactness/payload/seed-511a72df6.tsv (nightly: out/nightly/<stamp>/payload.tsv), by RPC.

## exact-payload-1 (this push)
- updatehackprogress: a crate loaded mid-hack lost vanilla's runs in the save gap (the window save is a live snapshot:
  vanilla's invoke keeps its phase; ours' `Init` restarts it a period after the load), so every send was one behind
  (drops-backpack-s21: 282 vs 283). loot/hackable.rs `gap_runs` adds the recorded `hack_ticks` between the load and
  the pins' clock start. drops-backpack-s21 payload≠ 292 → 142 (updatehackprogress 184 → 0), combat2-eats-s18
  276 → 163.
- client_receiveteaminfo `joinKey`: vanilla's pooled PlayerTeam carries ResetToPool's "" (Rust.Data PlayerTeam.cs:615)
  and sends it; ours omitted it. Closes no action alone: `teamLifetime` differs first.
- Tracked (data/tracked/): vines-descend-s11 = teamLifetime (realtime at the send, ~2 ms off in live replays);
  inv5-beartrap-s31 = BatteringRam DriveWheelVelocity / DoorAngle, a missing physics port (owner exactness, next).

## Landed or queued earlier
- exact-horseground-1: RidableHorse.UpdateGroundNormal's ground samples for an unpinned horse (horse_ground.rs);
  clans-roles-s18 payload≠ 103 → 91.
- exact-cranetime-1: MagnetCrane `crane.time` is FixedTime (vehicle/crane_params.rs).
- exact-traintime-1: GetNetworkTime inside a fixed step is the step; BaseVehicle `baseEntity.time` is FixedTime. Vanilla's
  fixed grid phase (k/16+1/32 in r2 and autoprobe) is not captured: TODO(exact) in persist::clocks::fixed_time until the
  oracle line's tap records `Time.fixedTime` in `clk` (recapture approved).
- exact-decayload-1: all 391 DecayEntity.ServerInit load draws pinned (map entities first).

## Open
- BatteringRam wheel and door physics (client_batteringramupdate, 1,858 actions): next.
- Handed off: updateditemcontainer, client_recievelocalrelationships (translator line); per-entity payload pairing
  (gate line). updateditemcontainer's top field is the container `temperature` (@13–15: the player's
  `currentTemperature`, PlayerInventory.UpdateContainer), not Item serialization; @7/@9 are container uids < 2^16,
  which `payload::rewrite` skips.
- Other load draw sites: MetabolismAttribute.Reset 52, PuzzleReset.ResetTimer 50, IOEntity.Init 21,
  BasePlayer.RefreshColliderSize 8, BuoyancyPoint.Start 6, NPCPlayer.ServerInit 4, ticks (JunkPileWater 8, ServerFall 4).
- Re-pin: tools/det-repin.sh on out/coord/repin-next.txt under a new tag, gate queue quiet.
- Ballista ClampPitch 1-ulp lift step: not traced.

## Scripts (out/exactness/, untracked; usage in each docstring)
- differ-bisect.sh / differ-bisect2.sh, horse73.py, upd.py, pbfields.py, pbdiff.py, savdecay.py, sheep.py, align.py.
- Payload bytes: a local `eprintln!` in payload.rs `first_diff` printing both args' hex (not committed).
