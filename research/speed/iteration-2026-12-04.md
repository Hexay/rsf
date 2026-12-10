# Where agent time went (24 h to 2026-12-04 10:03Z)

12 fix agents + main, 226.7 agent-hours of wall. Agents were blocked on a job 86% of the time (169.7 of 198.1
job-hours); model time was 27.2 h.

## Ranked

Each agent's background-job seconds are charged to the lock state of its own worktrees at that second (10 s
steps, one state per second, ranked hold > wait; replay-at when the job calls it and an rf-bisect build runs).
Thrash = 04:37–08:35, three lto=off rsf_server rustcs in every heavy slot (fixed by fix-thinslot, 4e1cd21cf).

| # | cause | agent-h / 24 h | without thrash | fix |
|---|---|---:|---:|---|
| 1 | gate wait (A/Bs) | 46.5 | 38.7 | this branch, below: −13.7 h simulated |
| 2 | prepush build hold | 29.4 | 21.6 | none (see Not changed) |
| 3 | replay-at builds (A/B binaries, mostly branch-HEAD B sides) | 26.9 | 19.2 | none: needs a decision |
| 4 | gate hold (A/Bs) | 27.7 | 23.9 | the work itself |
| 5 | agent cargo builds, wait + hold | 16.3 | 16.2 | none |
| 6 | prepush build-lock wait | 4.6 | 4.5 | none |
| – | thrash window, all rows | 31.7 | – | fix-thinslot |
| – | job running, no lock (filtered regress, vanilla, wait loops on others) | 49.3 | 45.0 | not a queue |

Inside row 1, by gate class (observed waits): full 28.5 h (36 holds, incl. 15 untagged ones from old locked.sh
copies), med 9.3 h (11 holds, 7.2 h held), small 5.6 h, wave 2.9 h.

- **Meds waited on a busy main slot while the small lane sat idle.** Lane2 held 1.4 h in 24 h (6%); med A/Bs
  (13–100 entries) may not use it, and behind an aged full (>3600 s waiting ranks with them) they waited 379–6547 s.
- **Undeclared scripts queued as full.** rf-clocks ran six scratch scripts (`pinpilot.sh`, `pilot-all.sh`,
  `rtpilot.sh`, `diag13.sh`…) under `locked.sh gate`: holds of 1–270 s, waits of 70–14977 s (9.2 h; 5.0 h outside
  the thrash). locked.sh can't read their entry count, so they ranked as full.
- **Void A/Bs:** 5 reports with 600 s timeouts held the gate 6.9 h (envtime, rttime2, pxab4a, two more); all but
  one (09:12, beside the 09:36 prepush clippy rustcs at 13.5/8.2/7.5/5.3 GB) ran in the thrash. fix-thinslot covers both.
- Repeated full A/Bs are rare now: 35 full holds for 46 merged branches; one `full-again`.

## Fix (fix-speediter)

1. **Meds may take the small lane when the main slot is busy** (tools/locked.sh, lock-class.sh small_lane): -j
   capped at 3 like smalls; a med prefers a free main slot (-j 7). Bytes can't move: each entry replays in its own
   child. Memory: the lane's 3-replay budget is unchanged (research/speed/build-memory.md § Budget); it is just busier.
2. **A gate command whose entry count locked.sh can't read is refused** unless it declares `LOCK_ENTRIES=<n>` or
   `LOCK_CLASS=full` (waves, LOCK_PRIO, exempt). hunt.sh and `task rebank` now declare full; a whole-set
   det-twice counts as 0 (full) instead of unknown.

### Expected (trace-driven replay of the day's gate holds)

`gatesim.py` replays every local gate hold at its request
time and observed duration through locked.sh's queue rules: main slot + lane2, classes, aging; remote-lane holds
left out. Open loop; a med moved to lane2 runs 1.9× longer (-j 7 → 3; research/speed/gate-throughput.md: 0.43 vs
~0.23 entries/s). It reproduces 40.8 h of the 46.3 h observed wait (it doesn't model merge-pending drains).

| policy | gate wait h | wait + hold h |
|---|---:|---:|
| now | 40.8 | 62.0 |
| med on lane2 | 25.5 | 52.1 |
| declared counts (holds < 600 s declared small) | 36.3 | 57.6 |
| both (this branch) | 21.7 | 48.3 |
| both, med 2.5× slower | 21.7 | 51.8 |
| 18 h before the thrash: now → both | 28.0 → 17.2 | 43.0 → 34.1 |

Saving: ~10–14 agent-hours/day of gate wait+hold. Not modelled: three more replays beside a full A/B slow it when
the box is CPU-bound (one gate + 2 rustcs is already 87–97% busy, gate-queue.md); smalls wait +1.2 h when a med
holds the lane.

## Not changed, needs a decision

- **replay-at B builds (row 3):** ~70 rf-bisect builds/day, 79 of 85 keys branch commits (a full A/B's B, built
  thin). The same push also builds rsf_server lto=off twice more in the agent's tree (iteration, prepush). In a
  closed loop with a saturated gate, cutting build time mostly moves the wait to the gate; it pays once gate wait
  falls. Option: prepush builds `RSF_LTO=thin` and archives target/sim/replay as `out/bin/<HEAD>` (one build
  serves both); costs prepush ~+3 min and a thin slot.
- **Prepush (row 2):** 23 prepush logs outside the thrash, stage medians: build 490 s, test-build 69 s, test 44 s,
  clippy 99 s, clippy-features 148 s; total median 1280 s (p90 2317), the rest build-lock wait. clippy-features re-checks rsf_server with
  physx,steam; dropping it pre-push would weaken the push check (main's call).
- **A-side cache:** 16 of 32 full A/Bs replayed A (3.9 h of gate hold); misses after truth installs, measured in
  gate-throughput.md § A-side cache.

## A-side misses (follow-up)

15 of the 32 full A/Bs in the window replayed A (11,950 s of A side). From each report's `a: N of M … (K had A's
outputs)` line, the A sha in the agent's log, the wave logs and bake mtimes:

| cause | runs | A s | status |
|---|---:|---:|---|
| agent's tools/ copy predated the 12-03 cache fixes (20873182f: judge equivalences; RSF_LTO key) | 4 | 4416 | fixed on master; gone once worktrees merge |
| B moved every entry: A replayed for its statediff (key hit, sums differ) | 4 | 3561 | by design (decisions 2026-11-24) |
| A wasn't a wave archive: an agent's branch commit (2fafad222 as a proof's A; rearm vs 1da5a45cd) | 2 | 2239 | agent choice; the brief already says A = merge base |
| out/physics/26139947/worldmodels.{bin,root} rewritten in place 22:25:03, after the bases' seeds | 3 | 1880 | no wave installed then; writer unknown (rf-wmbake's prepush ran 22:19–22:38); the brief forbids in-place writes |
| wave archive missing: bin-archive.sh not executable (waves 11:23, 12:03) | 1 | 835 | fixed (mode-bit test) |
| replay-at rebuilt the new master 32 s after its push, before the wave archived it | 1 | 546 | **fixed here** |

The key mechanism works: from a worktree at master b3946d452 (archive 1b8c778fc), all 252 entries' keys hit the
cache (`replay regress key` against out/ab-cache, 2026-12-04 10:40).

**Push-to-archive race.** merge-wave.sh and merge-verify.sh (since deleted) pushed first and archived second (~60 s later at
b3946d452). A replay-at of the new head in between finds no archive, builds a thin binary that isn't
byte-reproducible, and keeps it: bin-archive skipped an existing `out/bin/<sha>/replay`, and for a ratchet head the
rebuild sits at the exact key, so replay-at never walks to the wave's merge archive. Every A/B on that base then
misses. rf-bisect builds started within 180 s of 8 of the 23 pushes; at 51f4324c4 (a ratchet) the rebuild is
certain: abbb2 took A = out/bin/51f4324c4, not the wave's 21482aa1a. Fix: both scripts archive before the push
(a failure is still reported after it); bin-archive replaces an archive whose bytes differ.

## How measured

- `mine-transcripts.py --hours 24 --rules research/iteration-speed-2026-11-21/mine-rules.json --json
  out/speediter/mine-24h.json` (sinks, per-agent jobs).
- research/speed/iteration-2026-12-04/ (deleted 2026-12-10; `git checkout 1f875a443 -- research/speed/iteration-2026-12-04
  research/iteration-speed-2026-11-21`): locks24.py (wait/hold by lock and class), attrib.py (rank table: miner
  jobs × out/.locks.log by worktree), abstats.py (A/B report.txt side times, cache hits, timeouts; takes a list of
  report.txt paths), gatesim.py (table above; `--policy now|med2|decl|both`). Window 1796292155–1796378600.
- After this lands: rerun locks24.py and gatesim.py `--policy now` on a post-landing day; med waits should fall
  toward the lane2 smalls' (2.2 h/35 holds) and no `[full] bash …` hold should appear.
