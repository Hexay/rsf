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

| locks resolve to the main checkout's out | fix-speed-lockdir | a private out/ is refused | no private slots (rf-gen2fsm-base ran a 10.6 GB rustc beside another) |
| a changed `use` line selects its file's tags | fix-speed-usesel | stricter: before, it selected nothing | correctness, not speed |

All four speed cuts landed (waves 274, 275, 277, 278). Prepush → `RBUILD_PREFER=remote` belongs to the tooling
agent and follows lanes. The A/B rule (iterate on ≤10 targeted entries; one full A/B with control before
the push) is in the brief.

## Measured, not changed

- buildbox heavy lock 1 → 2: rsf_server rustcs peaked at 16.0, 15.0, 13.7 GB RSS with MemAvailable down
  to 14.3 GB on the 31 GB box (90 min, 2144 samples, 5 s). Two at once don't fit; keep 1.
- Coverage narrowing for rsf-ai/rsf-physics (a hunk in a fn led by `cover::hit` selects by that tag):
  12 waves in 48 h touched them; under the sound rule 0 of 12 narrowed, and even with every port fn
  covered 0 of 12 would. The churn is in helpers, items and bins, which only the name graph reaches,
  and its gaps (calls inside macros, same-file fallback, UP cutoff) can't promise zero misses. Dropped;
  reference: unpushed fix-speed-covsel c81681d8a.
- Tools-script waves on the docs-only path: 3 of 95 waves, 1 of them outside the gate's own scripts. Not
  worth the rules.

### Replay memory

- Gate -j 8 or a second gate slot: no. Per-entry peak PSS (smaps, 97 entries, 90 min) has a median of 1195
  MiB, p90 1386 and a max of 1551. PSS is within 2% of RSS: it's private anon (heap + malloc arenas).
- 8 replays at p90 + 16384 rustc + 3025 other anon = 30497 MiB against MemoryHigh 30720. That leaves no
  room for page cache. 7 (gate -j 6 + one filtered) = 29111 (before the cuts below). So `regress run` outside the gate takes one
  slot at -j 1 (tools/replay/src/regress/slot.rs).
- Heap at peak (heaptrack, vehicles-gunpairing, 1360 MiB):
  - The tap: 410 MiB, held three ways: Records 57, the global session 166, and per-member select_shared
    188, which decodes the same packets again.
  - load_world: 278 MiB (physics library files 171).
  - Spawn population: ~230 MiB (quadtree clones 66).
  - Vanilla probe records: 150 MiB (from a 36 MB probe.jsonl).
  - Save restore + dungeon cells JSON: 137 MiB.
- fix-speed-tapmem decodes each tap line once and frees the raw lines and merged packets before the boot.
  On gunpairing the tap went from 410 to 189 MiB. Heap peak went from 1.43 to 1.19 G, RSS from 1617 to
  1376 MB, and runtime from 145 to 129 s. Full A/B: 0 DIFF of 232.
- fix-speed-probemem stores each probe record's fields in a sorted boxed slice: probe records went from
  150 to 60 MiB. fix-speed-quadshare puts the spawn quadtree behind an Arc. With all three cuts,
  gunpairing's RSS went from 1617 to 1218 MB and heap from 1.43 to 1.04 G.
- Gate PSS after the cuts (wave 311, 208 entries): p50 992, p90 1087, max 1323 MiB. Gate -j 7 plus the
  one filtered replay is 8 at p90: 8 x 1087 + 19409 = 28105 MiB, which leaves 2.6 GB for page cache.
  -j 7 alone at p90 is 27018 MiB. So the gate runs at -j 7 (fixgate, merge-wave/merge-batch, ab-bytes).

## Proposed, not implemented (they would weaken or change a check)

- data/vectors, data/repro, data/fidelity → no ALL. 5 of 59 merges. Rejected for now: rsf-server and
  tools/replay name both paths, and the regress key hashes all of data/, so inertness is unproven.
- DIFF A/Bs: skip the A rerun (statediff only) and judge from cached sums: 2.4 h/48 h, but it loses the
  per-entry statediff that agents read.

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
