# fix-speed handover

Branch fix-speed (worktree /srv/agents/work/rf-speed, cut from origin/master 26dae6aa1). Measurements and ranking:
research/speed/gate-sinks.md. Approved order (main): #2, #1, #3, #5, one push each; #4 (wave spacing) is main's.

## Done
- #2 judge outside the gate: tools/ab-bytes.sh split hold, tools/ab-split-test.sh (sourced by wave-tools-test.sh).
  E2E out/speed/split-e2e (runs.txt, before/after/after-cache): same verdicts, judge 6–8 s outside the gate.

## In progress (uncommitted in the worktree)
- #1 A-miss refusal: tests in tools/ab-amiss-test.sh; ab-bytes.sh code not written yet (queue-time keys via `keys`,
  newest out/merge-wave/*/head with a non-zero ab-seed, FULL_A_MISS=1 override; full A/Bs only, AB_CACHE!=0).
- #5 per-entry timeouts: tools/replay/src/regress/run.rs reads RSF_REGRESS_TIMEOUTS (`<entry> <s>` lines); ab-bytes
  must write it from out/merge-wave/*/regress.txt `[Ns]` p95: max(120, 5×p95), unlisted entries keep 600. Not built.
- #3: decision text lives in docs/net/replay/REGRESS.md (cache paragraph, "a verdict never rests on a hash mismatch")
  and research/iteration-speed-2026-11-24/REPORT.md:38; REGRESS.md becomes the canonical home of the reversal.

## Facts
- tools/wave-tools-test.sh must run with a scratch dir outside any git repo: under out/ the toy repos resolve to the
  main checkout and locked.sh refuses their private out/ (~50 false FAILs).
- Consumer: fix-det (agent a431a96288a1239cf) adds a physx build to ab-bytes.sh after our pushes land; told to build
  before the queue (pins), never inside the held section. Message it on each landing.
