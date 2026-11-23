# Determinism handover (fix-det-wobble, round 7, 2026-11-23)

Goal: every replay A/B decisive. Two suspected non-determinisms; neither is in ours on master ab91d4f21.

## 1. Join-frame "wobble" (herd2-savepose-r3 joined at frame 236 vs 254)

Not load. The pair in out/livestock/wobble/ differs in server args: every "on" run carries
`+rsf.framegrid 1`, which the "off" runs lack. out/livestock/score.sh loops `grid in "" "+rsf.framegrid 1"`
and passes it as `SHADOW_EXTRA` into shadow.sh. The "after score.sh's 10 replays" shadow runs were its grid
pass, so the comparison was grid vs default. The grid steps only on vanilla's frames (SESSIONS.md § Frame
grid), so frame numbers shift and draws match. See the report.txt `repro:` lines of off-frame254 vs
on-frame236.

Proof on master's binary (out/bin/ab91d4f2177f2715c12745477e9d1fcb29ad00e9/replay):
- herd2-savepose-r3, default, run twice: join draw (randlog i 4020, colliders.rs:191) at frame 254, byte-identical runs.
  With only `RSF_REGRESS_SERVER="+rsf.framegrid 1"`: frame 236. That is the reported pair, with no load.
  Runs: out/det-wobble/runs/{def1,def2,grid1}/.
- Load test (scratchpad det-wobble/load.sh, one gate hold): round 0 unloaded, rounds 1–5 `nice -n 19`
  with 14 busy loops on 16 cores (loadavg 19–24), round 6 inside `systemd-run --user --scope -p MemoryHigh=2G`
  (-j 3, item entries 2–3× slower). 12 entries: herd2-savepose-r3/-r4, livestock-herd-r3, ai5-roam,
  ai9-bears, ai10-critters, and wave 81's six timeouts (itemphys-poses-s40/-s10, itemact-consume-s5,
  itemact-throw-s31, items-woundsave-s32/-s40). Every output of every round equals round 0 (run-dir names
  normalized in report.*/server.log): **0 diffs, 6 rounds × 12 entries**. Runs: out/det-wobble/runs/master/r0..r6/.
- Audit of wall-clock reads that could feed the sim (fast/multi_drive path): JOIN_TIMEOUT/LINGER are
  virtual-clock (`secs()` on the lockstep clock). clans `wall_clock`, persist `unix_now` and capture
  `record` fall back only without `Persist`/a virtual clock. director's run id is a label. life.rs/multi.rs
  `Instant` only time the run. bevy_ecs is built without `multi_threaded`. Boot `thread::scope`s join
  before the sim runs.

Wave 81's 6 timeouts (out/merge-wave/20261122-225816/regress.txt; ~6 s entries killed at 600 s): the
regress harness's wall-clock kill (regress/child.rs `wait_bounded`, run.rs `TIMEOUT_S`). It gives
ERROR, never other numbers. The killed logs (thread states, memory.pressure) were pruned. The same six
were the most pressure-sensitive here (6→17 s at MemoryHigh 2G), which fits the memory note's thrash
explanation. Not changed: a CPU-time limit would not help, because direct reclaim is charged as sys time.

## 2. ai5-roam / ai9-bears / ai10-critters master-vs-master diffs

Already fixed by fix-detai (merged a5e264d3b, 2026-11-21 20:38): `animal::shadow::init`'s HashMap walk
plus a time-only stable sort reordered the brains' table (REGRESS.md § Determinism). Every ai diff I found
in out/*/ab*.log predates that merge (exactai/ab-guards.log, exactsmall/ab-*.log, 11-21 18:xx). Since
then: livestock/ab.log (11-23 00:48) is all same, det-twice on master is 0/3 (out/det-wobble/ai-master/),
and the load test above passes 6/6 rounds identical, aitrace.jsonl included.

## 4. replay-at builds on buildbox (push 3)

- tools/replay-at.sh built locally in the shared ../rf-bisect. A 66-min local build there (fix-dismount's
  259d7137f) overlapped wave 97's build, which then took 68 min instead of ~7.
- Now `RBUILD_PREFER=remote-only` (new in tools/locked.sh): wait for a buildbox slot, and use a local slot
  only while buildbox is down (probe state or exit 74), or when the command can't build remotely or
  REMOTE_SLOTS=0. Concurrency was already safe: replay-at holds out/bin/.replay-at.lock across
  checkout, build and copy, so rf-bisect has one builder at a time, local or remote.
- Proof: dfeef3312's local archive was moved to out/det-wobble/local-bin/ and rebuilt through the new
  path ([remote], 651 s). Same archive layout (build.json + replay; the sim binary links no
  libsteam_api.so). The binaries differ in bytes (separate links), and replay outputs over 12 entries
  are byte-identical (out/det-wobble/rb-*.log).

## For the next agent

- Before calling a pair "wobble", diff the `repro:` lines in the two report.txt files. Env-passed server
  args (RSF_REGRESS_SERVER, SHADOW_EXTRA) are part of the run.
- Reproduce load with scratchpad det-wobble/{load,run,hog}.sh (hogs self-terminate after 300 s).
  Copy each run dir out before a later run prunes it (`--keep 200`).
- Open: a short memory-pressure budget for wave timeouts (e.g. read memory.pressure before the kill and
  extend once) is harness work. It is optional and not determinism.

## 3. Past deadlines in `Sim::next_deadline` (push 2)

- Cause: every driver steps at `max(deadline, now)`. When a source's deadline sits at or before a step
  that already ran and that step didn't take the source's work, the next step lands at the same `now`.
  It is a zero-dt frame with `SimTime.frame` += 1, and it repeats forever. Vanilla-side input:
  fix-tapframes d2643c72a's puppet `next_due` returned a step's send-frame `tt`. That was earlier than an
  untimed event queued ahead of it, so `puppet::frame` never popped it.
  Window: out/botfarm/tapframes/r4 (3 bots, `--session all --from-mark start-4 --to-mark end-4`).
- Fix: a source whose deadline is ≤ the last step's time (once a step has run) drops out, leaving the
  next frame (`now + frame_period`). That matches vanilla, where an overdue Invoke runs in its next frame.
  A hit is a bug in that source, so `Sim::step` reports it as a validate line, once per frame:
  `deadline: <source> due …s, not after the step at …s: next frame`.
  Test: free_clock.rs `a_deadline_the_last_step_left_due_waits_for_the_next_frame`.
- Proof: out/det-wobble/r4/. d2643c72a hangs after "window open at 326.289s" (killed at the 900 s cap,
  base1). d2643c72a + the final guard (local ref refs/det-wobble/r4-probe2, out/bin/0c0a390ed…/replay)
  finishes with one validate line (puppet at 358.205 s), and runs v1–v5 are byte-identical.
- Byte A/B, all 193 entries, master f78f0dca0 vs 363ca1f0e (out/det-wobble/ab2.log): 193/193 pass both
  sides, 0 DIFF, 0 entries with a `deadline:` validate line.
  The control (ab2-control.log) had 24 thrash timeouts on side b (memory.pressure full ~35%, swap full).
  Those 24 were re-run alone in ab2-control24.log.
- fix-tapframes reverted its next_due to master's and pins frames in puppet::pin_to_frames. r4 stays
  the regression case for this guard.

## Files read

- tools/replay/src/regress/child.rs:19-33 wall-clock bounded wait; run.rs:91,114 600 s default, `--timeout`.
- tools/replay/src/client.rs:15-16 LINGER 3 s, JOIN_TIMEOUT 90 s (virtual clock in fast.rs:206,221).
- crates/rsf-server/src/clans/mod.rs:141-149, persist/mod.rs:79, net/capture.rs:31: wall fallbacks only.
- crates/rsf-server/src/clans/db.rs:60-66: seed via read-only backup (not the timeout cause; items-woundsave-s32 has no clans db).
