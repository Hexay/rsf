# Where agent time went (48 h to 2026-11-26 14:53Z)

Sources and scripts are listed under "How measured". Every agent job that queues for a shared lock blocks
its agent, so lock wait plus hold is agent wall time. The waits overlap across agents: these are agent-hours,
not wall-clock hours.

## Ranked

| # | sink | n | wait h | hold h | total h | note |
|---|---|---:|---:|---:|---:|---|
| 1 | byte A/B (gate lock) | 231 | 34.8 | 29.4 | 64.2 | one gate lock; 96 of 106 found runs had all 232 entries |
| 2 | prepush (build lock) | 185 | 18.3 | 32.1 | 50.4 | remote-only; wait p90 1246 s, hold p90 1703 s |
| 3 | replay-at builds | 166 | 17.8 | 30.1 | 47.9 | 161 of 166 were branch shas (the agent's own B), not merge bases |
| 4 | agent cargo builds | 274 | 18.3 | 18.4 | 36.7 | local + remote |
| 5 | vectors test builds | 141 | 10.4 | 16.4 | 26.8 | |
| 6 | merge waves (serial wall) | 95 | – | 25.6 | 25.6 | mean 1011 s; 88 branches verified, 28 NOT LANDED (13 held for another branch's clippy) |
| 7 | wave fixgate build | 89 | 3.3 | 11.5 | 14.8 | inside 6 |
| 8 | wave regress | 82 | 4.3 | 6.6 | 10.9 | inside 6 |
| 9 | vanilla (captures, repro, truth) | 107 | 0.0 | 4.3 | 4.3 | never queued |

Nested heavy-rustc holds (1084, 11.5 h wait) sit inside rows 2–5 and are not added.

## Causes

**Build queue head-of-line blocking (rows 2–5).** In locked.sh, only the queue head could take a slot,
and a remote-only head (prepush, replay-at: `RBUILD_PREFER=remote-only`) takes only a remote slot. Local
slots were busy 34.7 of 96 slot-hours; remote slots 73.8 of 96. Buildbox's single heavy-rustc lock was busy
23.4 of 26.0 h (90%) in its log. Outside merge builds (when the yield is legitimate), 2469 of 4379 build
wait-minutes had a local slot free. In 2183 of those, a remote-only waiter was at or ahead of the head:
1538 min were remote-only jobs waiting for buildbox, and 645 min were local-capable jobs stuck behind them.

**replay-at runs as remote-only (row 3).** It was set on 2026-11-23 06:10 (29e3eb37f) after wave 97's
local build ran 68 min. The local heavy-rustc lock, which stops that from recurring, landed the same
evening (f488f3ad0). 783 replay-at wait-minutes had a local slot free outside merges.

**Full A sides for a fresh base (row 1).** 56 of 106 found A/Bs replayed a full A side (≥100 entries).
29 of those were cache misses (mostly-same verdicts, 2.8 h of A wall) right after a wave had replayed every
entry with that exact binary; the other 27 were reruns for DIFF statediffs (2.4 h). A control against a
fresh base costs two full sides (about 750 s); 12 full controls passed on 11-26 alone (out/ab-cache *.ctl
mtimes).

**Why A/Bs are full.** ab-needed over 59 of the 91 merged branches: 49 ALL, 5 entries, 5 skip. The ALL
reasons were rsf-server helpers that reach no port fn (17), linked crates (rsf-physics 9, rsf-ai 3,
rsf-unity 1, rsf-io 1, tools/replay 4), newly instrumented tags (6), Cargo.lock (2), and data/ files
(data/vectors 3, data/repro 1, data/fidelity 1).

## Cuts

| cut | branch | check kept | expected |
|---|---|---|---|
| per-lane FIFO in locked.sh | fix-speed-lanes | none touched | ≤645 wait-min/48 h for local-capable jobs; prepush/replay-at unchanged until (b) |
| replay-at prefers remote, takes a free local slot | fix-speed-replayat | same build, same archive | ≤783 wait-min/48 h; local build faster (300 s vs 505 s cold) |
| wave seeds ab-cache with its run dirs' sums | fix-speed-abseed | control still compares two independent runs; a cache hit only confirms `same`, never decides DIFF | ≈2.8 h A wall/48 h, plus one side of each fresh-base control |

(b) prepush → `RBUILD_PREFER=remote`: owned by the tooling agent, follows fix-speed-lanes.

## Proposed, not implemented (they would weaken or change a check)

- data/vectors, data/repro, data/fidelity → no ALL. 5 of 59 merges. Rejected for now: rsf-server and
  tools/replay name both paths, and the regress key hashes all of data/, so inertness is unproven.
- DIFF A/Bs: skip the A rerun (statediff only) and judge from cached sums: 2.4 h/48 h, but it loses the
  per-entry statediff that agents read.
- "Reaches no port fn" → ALL (17 of 49 ALLs): narrowing needs a call-graph proof per helper.

## How measured

- Scripts (session scratchpad, not tracked): locks48.py (parses `out/.locks.log`, multi-line commands,
  classifies by worktree and command, 48 h window), hol.py (per wait-minute: local slot occupancy, merge
  build active, remote-only waiter ahead), heavy.py + awk over buildbox `~/rsf-build/jobs/heavy.log`,
  abstats.py (106 A/B `summary.txt`/`report.txt` under out/ab-runs and agents' `--out` dirs).
- Waves: `out/coord/logs/wave*.log`, last `[Ns]` stamp, VERIFIED / NOT LANDED lines.
- ab-needed: `tools/ab-needed.sh $(merge-base p1 p2) p2` on each first-parent merge. 59 of 91 completed;
  the loop's stdin was eaten by a child.
- Gaps: locked.sh logs a hold only when it ends, so killed jobs (the 58-min replay build) are missing.
  125 of the 231 A/B holds left no report (tmp `--out` dirs).
