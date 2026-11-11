# Regress gate cost (2026-11-11, fix-gatespeed)

## The 150–190 s entries were memory throttling

The six "slow" entries of the 15:37 fixgate log (social2-poi-s38, turret-flap-s12, …) ran while the
session scope sat above `MemoryHigh` (6 GB; four rsf-server rustc's in it). Every allocation went
through `__mem_cgroup_handle_over_high`: a lone turret-flap replay spent 0.3 s user, 224 s sys in
6 min. Under a healthy scope it takes 12 s. Check `memory.pressure` of the scope before reading
per-entry times; the fix is the scope size (MemoryHigh=22G), not code.

## Profiling a replay

`perf record --call-graph dwarf` resolves no user stacks for the replay binary here; `samply record
-s --unstable-presymbolicate` does. Compare builds by `perf stat -e instructions:u` (stable under
load), and results by `report.json` minus its `repro` lines, `ours.jsonl`, `randlog.jsonl`,
`probe.jsonl`.

## Where the time went (attacked-fireball, master 5bbc578f, 115 G instructions)

Per-frame scans, not the long windows: spoil's full item walk with a SipHash map insert per food
item (12%), sentry `TargetScan`'s `Vis.Entities` (11%: BVH + grid walk, sort, alloc), fresh
`world.query` QueryStates (~9% across 15 systems), eager per-mesh BVH builds at load (4%), deps'
debug assertions (9%). Opt-level 1→2 on rsf-server/rsf-physics: −9%; 2→3 a further −3% for
+4 s per touch-rebuild (not taken).

## Proof

Full `regress run -j 6 --fresh`, same tree, data/regress at 5bbc578f: all 156 per-entry lines
(differ, unmapped, kicked, probes≠, state≠, causes) identical with the timing stripped.

| binary | sum of entries | slowest | wall -j 6 | user CPU |
|---|---|---|---|---|
| master 5bbc578f | 2455 s | 34.4 s | 422 s | 2188 s |
| fix-gatespeed | 1418 s | 19.0 s | 242 s | 1242 s |

Left: load is now ~38% of an entry (truth/building JSON, spawn distributions, pins built as a
`serde_json::Value` then parsed back by the server); per-frame vehicle seat lookups
(`seats_of`'s `parent_of` over every mountable) and noclip `casting_owners` (~4% each).
