# Divergence tooling: what would find divergences faster (2026-11-04; status 2026-11-27)

Ranked candidate tools by divergences surfaced per effort. Most have shipped; this keeps why they were
wanted and where each lives now. Current usage: docs/net/REPLAY.md § Which tool.

## The problem, as measured on 2026-11-04

- **Cascade.** Across 212 hunt-5 connections the differing-action rate per window quarter was 11.5%, 19.8%,
  22.6%, then 25.7%; the median first divergence came at 20% of a connection's actions. Roughly half the
  late-window differences cascaded from earlier ones ("s27: vanilla's player died at #103 and ours at #115,
  which shifted everything after").
- **False regressions from draw order and archetype order.**

  | agent | cost | cause |
  |---|---|---|
  | saved timers | 150 m, 9 full regress runs | one startup draw broke 8 entries |
  | hackcrate | 97 m, 6 runs | draw/id shifts |
  | combat wave 3 | — | an all-zero `GroundWatchFails` insert reordered archetypes: uids +4 |
  | perf-replay | — | a new resource reordered queries |
- **A vanilla-side change taken for a regression.** One agent spent 457 s plus two replay builds to show
  hunt-5's dropped-item causes were capture-side (10 → 23 dropped items in the same seeded scenario).

## Ranking and status

| # | tool | wanted for | status |
|---|---|---|---|
| 1 | Segmented windows re-synced from vanilla's saves | localize state divergences to ≤15 s, stop cascades | shipped: botfarm `--segment K`, `triage --segments` (BOTFARM-RUN.md § Segments) |
| 2 | Determinism kit: per-site draw streams, ours' draw log + diff, order canaries, port-probe lint | remove the false-regression class; name every missed or extra draw site | shipped: per-site streams (replay/REGRESS.md), `+rsf.randlog` + `replay randdiff` (replay/STREAMS.md § Draw log), `+rsf.canary` + `regress run --canary` (§ Order canaries), `porttags lint` (`#[crate::probe::hit]` on every port fn) |
| 3 | Capture-change classifier, per-sha binary archive, bisect | "vanilla changed" vs "we regressed" without an agent; bisect without rebuilds | shipped: `out/bin/<sha>/replay` (`tools/replay-at.sh`), `botfarm triage <run> --vs <prev-run>` (BOTFARM-RUN.md § Comparing runs), `tools/regress-bisect.sh` |
| 4 | Probe vectors: vanilla's recorded (args → ret) as offline tests | ulp/formula divergences without replays | shipped: rsf-vectors, `data/vectors/` (PROBES.md § Vectors) |
| 5 | Call-path probes for one cause | which branch vanilla took, without hand-written probes | shipped as call chains: `callees = N` / `callers = N` in a probes entry (PROBES-CONFIG.md) |
| 6 | Vanilla-side fault/edge injection | server-side edges `mutate` doesn't reach: tick hitch, save mid-action, entity kill during an RPC | open |
| 7 | Time-bisect with `--until` | — | `--until` exists (REPLAY.md); the action-level first divergence plus #1 cover the rest |
| 8 | Per-subsystem property tests | — | not pursued: without a vanilla oracle they test ours against itself; #4 is the oracle-backed version |

## Open: fault injection (#6)

A segment boundary (#1) is the natural injection point: kill an entity, hitch a tick, or save mid-action at
`seg-<k>`, then replay the segment from vanilla's save. Until it exists, `--scenarios mutate` covers the
input-side edges (BOTFARM-RUN.md).
