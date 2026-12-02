# fix-subs handover (2026-12-01, devbox2)

## Result
- Tool bug fixed: sendcounts (and firstdiv_wire's window mode, groups_passes) read vanilla's raw tap.jsonl
  wall stamps against report.json's window, which is on warped `Time.time` (run.rs warps every capture
  stamp). Vanilla's window ended 10–25 s early in wall terms → false "vanilla 0" / "ours more" rows. Now
  vanilla's stamps go through `Warp::of_capture(tap)` (warp.rs) first.
- Subscriptions: no divergence. Per conn, cow 24893 (livestock-firstsnap-r1: 78/100/113 both sides) and cow
  12664 (gather8-mutate-live: 25 conns, identical counts per conn) match vanilla exactly once on one clock.
  Lamb 34445's extra conns (ours 10, 11) are its known walk-on (research/ai/livestock.md § Follow).
  Remaining ours-more animal rows (ai12-hunt bear 28866, ai9-bears 26111, ai8-hunt 26204, ai8-herd boar
  26222, ai12-hunt boar 28891) are single-conn AI/death divergences (vanilla destroys/stops the animal), not
  subscriptions. No vanilla-code change made.
- data/replay-sendcount-known.toml rebased from a full run: 34 groups gone (all "ours more": every animal
  EntityPosition/Entities group but bear, boar Entities, hot-air-balloon Entities; scarecrow, corpses, mortar,
  magnet crane, cars, sub, rowboat, sam_static, tree_manager ours-more), 59 remain, 1 new (player RPC
  updateditemcontainer vanilla more, gather8-auto-s6), arrow EntityPosition worst 121→182 (clocks3-loot-w7).
  Rows: 1095 → 875; rows with vanilla 0: 116 → 0.

## Runs
- Full run: out/subs/full1.log (binary out/subs/bin/replay-fix, run tag last-rf-subs-2388393; 4 entries
  timed out under memory pressure, re-run in out/subs/err4.log, tag last-rf-subs-2558525).
- Sweeps: out/subs/sweep-{old,new}{,4}.json (old = master binary c5fbeddb0 over the same run dirs),
  comparison out/subs/cmp.txt. Scripts (scratchpad subs/): sweep.py, cmp.py, ent.py (per-conn sends of one id).

## Facts (path:range → fact)
- tools/replay/src/run.rs:70–73: every capture stamp (recs, marks, rand, clocks, spawns) is warped; report.json's
  window.start/end are warped vanilla time, ours_origin is ours' clock.
- Facepunch.Network/Network/Networkable.cs:131–377: SwitchGroup → OnSubscriptionChange → UpdateHighPrioritySubscriptions;
  UpdateSubscriptions(removeLimit, addLimit) budgets by group networkable counts (read, not needed: no divergence).
