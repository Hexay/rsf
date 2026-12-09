# fix-wallrt handover (2026-12-08)

## What landed

- `sim::real_skew(world, time)`: realtime − `Time.time` at `time`, from the pinned `clock_ticks.rt_steps`,
  else `RealTimeSkew`. `sim::real_time` and `autoturret::realtime` (`realtimeSinceStartupAsDouble`) both read it.
- Before: `autoturret::realtime` added only the start save's `RealTimeSkew`, so a vanilla stall recorded in
  `rt_steps` never reached its users: `conn::flood` (packet flood limits), `vehicle::owner` (spawn ownership
  timeout), `cctv_tick`, the emit binding.

## Proof

- Full A/B, local, A 525f9e5c2, B fb55fad98: 263 entries, 1 changed (livestock-herd-navtiles), state≠ 17→14.
  Run dir: rf-wallrt out/ab-runs/20261208-203220-2075699.
- The earlier sharded A/B (20261208-200228-1433058) was a false pass: every remote shard ran with B="0".
  Fixed on master in 649c30236.
- livestock-herd-navtiles: the capture has a 9 s wall stall (rt_steps skew 33.55 → 41.96 at tt 45.239).
  Ours' Player Tick flood kick now comes after 1173 ticks, vanilla's tick (out/snapqueue/floodsim.py
  <tap> 300); before the change it came after 1142.
  Item temperatures now match.

## Open

- livestock-herd-navtiles is still 2 above fix-snapqueue's expected 12. secondsAlive and secondsWilderness
  are 31 ms short (27.836 vs 27.867): ours handles the kicking tick one frame earlier. That's packet
  placement around the stall frame, not realtime. Untraced.
- Captures with no `frames` records at all keep the save's skew (rt_steps.rs header). The wall offsets
  (`warp::wall_offsets`, from any ClockTap record's t/tt) could place stalls there, but no failing entry
  needs it yet.
- clocks-s5 was offered as a realtime case. It isn't: its probe-fit terrain pins miss the slices where
  ShouldIgnore skipped the admin (out/clocks/handover.md; fix: recapture clocks-s5-t1, then a TODO(exact)
  slice fill).
