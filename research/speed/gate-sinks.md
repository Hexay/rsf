# Gate sinks (2026-12-08, devbox2)

Window: 12-08 11:00–22:45 (out/.locks.log holds gate history from 11:00). Sources: gate holds in out/.locks.log, every
A/B's report.txt and {a,b}.regress.txt, out/merge-wave/*. Scripts: out/speed/gate2/holds.py (hold → A side, B side,
rest per A/B), out/speed/gate2/idle.py (main-slot busy, idle with waiters).

## Where gate time goes

- **The main slot is saturated:** busy 10.1 of 11.8 h (full A/Bs 7.4, waves 2.4, small 0.3), idle with a waiter
  queued 0.42 h. About 2.8 holds wait at any time, so 1 h of hold saved is about 3.8 agent-hours.
- **Local full A/B holds** (8 with reports): A side 2.24 h, B side 3.48 h, post-replay work 0.68 h (164–475 s per
  hold: keys, sums, site maps, statediff of DIFF entries, settle). Remote holds' post-replay share: 981–3661 s
  (judge on buildbox plus the fetch of DIFF run dirs).
- **A-side replays:** key misses (no cached outputs for the A key) cost 3064 s in three runs (ab27, ab-kr2, pxab18;
  pxab18's A is a physx feature build, which no wave seeds). Key hits whose B differs replayed A only for statediff:
  defab18 171 entries / 4216 s, metabpin 77, ab-sg 84.
- **Timeouts:** 20 local and 7 remote entries hit the fixed 600 s limit. In the 113 wave regress logs of 12-01..08,
  most entries take ≤34 s, while AI entries reach 100–207 s (ai9-wolves 207, ai14-wolfpack 162).
- **Waves:** 12 waves × ~12 min regress hold = 21% of the main slot. Spacing is main's call (≥45 min, no tooling).

## Ranked fixes (approved by main, in this order)

| # | fix | est. agent-h/day |
|---|---|---:|
| #2 | judge outside the gate (split hold, below) | ~5 |
| #1 | refuse a full A/B whose A misses the cache for ≥50% of entries | ~6 |
| #3 | DIFF from the cached sums, no A replay for statediff; `--explain` on lane2 | ~5 |
| #5 | per-entry timeout max(120 s, 5 × p95) | ~2–3 |
| #4 | wave spacing ≥45 min (main, no tooling) | ~9 |

## Measured, not worth changing

- **Repeat full A/Bs:** 1 branch of 13 ran two in 72 h.
- **Building B while queued:** 16 of 20 full A/Bs queued within 33 s of their replay-at build (wait + hold median
  ~1000 s). With the main slot saturated, queueing earlier reorders the queue; the sum of waits stays the same.
- **Captures and shard halves waiting as full:** fixed in 291e2120d (capture lane) and 649c30236 (shardfix).

## Split hold (#2)

tools/ab-bytes.sh: the held run replays both sides, stores the cache, saves its state to `<out>/.ab-state/state.sh` and
exits, which frees the gate; the queueing process (its pid leases the run dirs) runs the judge as a child. Only the
judge prints a verdict, trailer or full A/B record. A held run that exits non-zero, a judge that dies, or a 0/1
exit without the trailer line is rc 2 with no record. A directly held run (`AB_HELD=1` without `AB_SPLIT`) and the
remote path judge in one process as before. Tests: tools/ab-split-test.sh.

E2E (out/speed/split-e2e, real gate, lane2, 12 entries: 6 DIFF, 6 same; A c5220e45a, B 525f9e5c2): master's
ab-bytes and this one gave the same summary and trailer (rc 1). Split runs: the held part ended with "replays stored
after 307 s / 269 s", then "judged outside the gate in 8 s / 6 s"; no state, pins or tree left. Here the judge is ~40%
of the ~21 s post-replay time. On a full A/B it scales with DIFF entries (one statediff each) and settle's
rm of every run dir. Both lines are now in every report, so each full A/B records its own split.

## A-miss refusal (#1)

At queue time a full A/B (cache on) computes A's keys (`regress key`, ~8 s for 263 entries) and is refused when half or
more have no cached sums. The message names the newest wave head with a non-empty ab-seed to merge, and says when that
head misses too: a newer wave dir without ab-seed.txt is a running wave whose truth install moved the bakes (retry
after it pushes), else the bakes changed since (a truth install). `FULL_A_MISS=1` overrides. Tests:
tools/ab-amiss-test.sh.

E2E (out/speed/amiss-e2e, 2026-12-09 01:30): A c5220e45a, B = master, all 263 entries: refused in 21 s, no gate
request, no run dir. All 263 missed, and so did the newest seeded master 92d94ca96: wave 20261209-011341 was running
and had rewritten out/truth/26139947/{monuments.*,instruments}.json after 92d94ca96's 00:34 seed. That A/B would have
replayed A for every entry inside the gate (~15 min of main slot).

## DIFF from cached sums (#3)

Decision text: docs/net/replay/REGRESS.md (Output-digest cache). Tests: tools/ab-sumdiff-test.sh.

E2E (out/speed/sumdiff-e2e, real gate, lane2, 12 entries: 6 that wave 36 changed, 6 not; A = wave 36's seeded head
bcdf8b9d9, B = 92d94ca96's archive): master's ab-bytes replayed A for the 6 DIFF entries (64 s) and held the gate 220
s; this one replayed none ("6 DIFF from cached sums, 0 replayed") and held it 138 s. Same summary, same trailer,
identical per-file same/DIFF lists for all 6. `--explain` on the run replayed both sides of the 6 (lane2, 164 s
held) with statediff (e.g. attacked-fireball: 2 entities differ) and gave the same 6 DIFF.

## Per-entry timeout (#5)

ab-bytes.sh writes `<entry> max(120, ceil(5 × p95))` for each entry with ≥5 PASS/FAIL/WARN `[Ns]` in the last 30
waves' regress.txt and exports it as RSF_REGRESS_TIMEOUTS (tools/replay/src/regress/run.rs; key-neutral in
cache.rs), which caps each at the global timeout (never looser than before). An unlisted entry (no wave history,
e.g. a new det entry) keeps the global 600 s. A/Bs only; waves keep 600 s. Tests: tools/ab-timeout-test.sh, run.rs
`timeout_tests`.

On 2026-12-09's history: 271 entries listed, 154 at the 120 s floor; 4 ai14/ai15 pack entries computed >600 s (max
813 s, ai14-wolfpack) and stay at 600 s. E2E: a listed entry at 3 s was killed "timed out after 3 s"
while the unlisted ai12-critters passed in 17.6 s; a real 3-entry A/B (out/speed/ab5) printed "limits: 3 of 3
entries from wave history", hit A's cache with the file exported, and gave 0 DIFF.

## Prepush fail-fast

prepush runs `porttags lint` and `pins` (tools/porttags-build.sh: no build lock) right after the trailer checks,
before the build-lock wait; fix-flare and fix-sysrandom2 failed lint after ~66 min. E2E: a real prepush with one
`#[hit]` removed failed "porttags lint FAIL" in 7 s with no lock request. `cargo test -p porttags` (~6 s warm) runs
there too: replay_unread_data_unnamed caught wave 37 and fix-calldiff3's prepush only after the build. prepush and fixgate --cargo also always
test porttags on a code push (wave 37: its tests read replay's sources as files, not deps).
