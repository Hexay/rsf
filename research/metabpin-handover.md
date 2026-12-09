# Handover: fix-metabpin line (metabpin, metabstart, splitflush, todphase)

Worktree /srv/agents/work/rf-metabpin. Scripts: out/metabpin/scripts/ (`python3 <script>`, cwd
/srv/agents/work/rustframework). Landed: fix-metabpin (a), fix-metabstart, fix-splitflush (b).

## (a) Metabolism tick cadence from UpdateMetabolism sends (landed)
- Unprobed users get `metabolism_rpc_ticks_by_user` (tools/replay/src/metab_cadence.rs): owner sends chained
  at 2.125 s (or 4.25 s over a silent tick), t = send − 0.2 ms, delta 1.0625. metabolism/pins.rs
  `pinned_tick` suppresses the own count only `RPC_HOLD` before a pinned tick.
- Hold-out (holdout.py): precision 97.7%, recall 91.3%. Full A/B out/metabpin/full2: 20 better, 0 worse.

## Window-start full snapshot (fix-metabstart, landed)
- `metabolism_sent_users`: when vanilla's first in-window owner send is a delta, EnterGame's
  `metabolism::pins::take_sent` clears needs_full/dirty and seeds the mask baselines (out/metabpin/full3).

## (b) Split-frame double flush (fix-splitflush, landed)
- `Subscriber.flushed` records each flush; a puppet step within `FLUSH_SPREAD` (4 ms) of a flush that sent
  the entity only poses. Full A/B out/metabpin/full4: dups 5617 → 3885 (vanilla 1993), regress lines
  identical; 6 entries 1–5 sends farther (ai11-critters, ai6-roam, mutate-r3, rocket-spawn-ground,
  io-devices-s10, clocks4-playerclocks-s2).
- TODO(exact): the 4 ms window is a heuristic. Exact: ours' puppet steps in vanilla's frame.

## (c) IO child createdThisFrame (diagnosed, no fix)
- scripts/iomiss.py lists the misses (35 = 12 entries × one IO child, every conn); scripts/around.py shows a
  conn's messages around a uid's first send.
- Queuing is ported right (groups.rs `switch_group_then` → `queue_for`). siege-wire-s4 debug: ours admits
  conn 5 at sim 564.0809 (empty), spawns at 564.0823, sends at 564.2048; vanilla admitted in the spawn
  frame after the console command. Phase grid admission one frame early.
- Send-burst pin ruled out (scripts/burstpin.py over out/subs2/grid/hold/*: 5223/28357 admissions send).
- TODO(exact): same frame-placement gap as (b).

## ToD phase from probed inventory temperature steps (fix-todphase)
- `tod_phase::by_frames` took the lowest phase the networked dateTime samples allow (1/30 s resolution,
  e.g. 155/256 agree). `clock_ticks.tod_steps` (tools/replay clock_ticks/tod.rs): vanilla's
  `PlayerInventory.UpdateContainer` type-0 temperature moves in whole ToD steps; one player's consecutive
  ticks (0.08–0.12 s apart, unique near-temperature match) give a step count; `narrow_by_steps` keeps the
  dateTime-agreeing phases whose clock steps match the most pairs. Log: both ranges, or "no probed steps".
- Full A/B out/metabpin/full5 (A = da79932a0, B = c8f7216fc) + full5b (bagpose rerun): 76 DIFF; regress
  lines 28 better, 10 worse (accepted). State≠ totals: dateTime 15 → 0, metabolism temperature 48 → 12,
  inventory temperature (×3 containers) 226 → 235. Per entry: out/metabpin/full5-invtemp.txt
  (research/metabpin-invtemp.txt). Cleared accepts dropped: deaths4-corpseorder-s8, metab-lifestory-s3.
  antihack3-vineterrain-s32 has no frames (head-start path), unchanged.
- Tried, rejected: sample frame shift −1/+1/+2, inventory hour before the frame's step (RSF_INVEARLY):
  none better on all (out/metabpin/todx.log, todshift*.log).

## Next: last-tick hour read (player 22723 class)
- With the narrowed phase, the 10 worse entries end one ToD step ahead on the last inventory tick
  (corpse-gather-s1: all 3 players +1 step; step counts between ticks match vanilla). Pre-existing, masked
  by the old phase. Find vanilla's read point with a probe on the deciding fn (BaseEntity.currentTemperature
  / TOD_Sky hour at InventoryUpdate), not by shifting frames.
- metab-lifestory-s3 player 22723 is off at every agreeing phase.

## Debug patches used (all reverted)
- RSF_DBGQ (queue/switch/flush traces), RSF_DBGT (inventory tick temperature), RSF_TODFRAC (forced phase),
  RSF_TODSHIFT, RSF_INVEARLY.
