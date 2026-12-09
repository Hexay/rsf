# fix-speed handover

Branch fix-speed (worktree /srv/agents/work/rf-speed, cut from origin/master 26dae6aa1). Measurements and ranking:
research/speed/gate-sinks.md. Approved order (main): #2, #1, #3, #5, one push each; #4 (wave spacing) is main's.

## Done (each: tests in tools/ab-*-test.sh, sourced by wave-tools-test.sh; e2e dirs in out/speed/)
- #2 judge outside the gate (330eabcbd): split-e2e. #1 A-miss refusal (90c315085): amiss-e2e.
- #3 DIFF from cached sums + --explain (feec7cbd9 + docs): sumdiff-e2e. Results: research/speed/gate-sinks.md.

## In progress (uncommitted; parked as out/speed/speed5.patch while #3's prepush runs)
- #5 per-entry timeouts: ab-bytes `timeouts` writes RSF_REGRESS_TIMEOUTS (max(120, 5×p95), ≥5 samples in the last
  30 waves; others unlisted = the global --timeout); run.rs reads it (`limit_in`), cache.rs NEUTRAL keeps it out of
  the key. tools/ab-timeout-test.sh passes. Needs: cargo test -p replay (run.rs, cache.rs named tests), a real e2e.

## Facts
- tools/wave-tools-test.sh must run with a scratch dir outside any git repo: under out/ the toy repos resolve to the
  main checkout and locked.sh refuses their private out/ (~50 false FAILs).
- Consumer: fix-det (agent a431a96288a1239cf) adds a physx build to ab-bytes.sh after our pushes land; told to build
  before the queue (pins), never inside the held section. Message it on each landing.
