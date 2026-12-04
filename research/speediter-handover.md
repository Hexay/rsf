# fix-speediter handover (2026-12-04)

Goal: rank where agents' edit → proof → push loop spent wall time over 24 h and cut the biggest avoidable part.
Measurement and ranked table: research/speed/iteration-2026-12-04.md (scripts beside it).

## Result

- Biggest sink: gate wait for A/Bs, 46.5 agent-h/24 h (38.7 outside the 04:37–08:35 thrash).
- Changed: med gate holds may use the small lane while the main slot is busy (tools/locked.sh); a gate command
  with no readable entry count is refused unless it declares LOCK_ENTRIES or LOCK_CLASS=full (tools/lock-class.sh;
  hunt.sh and `task rebank` declare full; brief § Locks and waiting).
- Expected: gate wait+hold 62.0 → 48.3 agent-h/day on the day's trace (gatesim.py).
- Tests: tools/gate-class-test.sh (via tools/wave-tools-test.sh): med on lane2, med prefers a free main slot,
  101 entries wait, undeclared refused, a wave's undeclared let through.

- Follow-up (A-side misses, iteration-2026-12-04.md § A-side misses): merge-wave.sh / merge-verify.sh archive
  before the push; bin-archive.sh replaces a differing replay-at rebuild of the same commit. Test in
  wave-tools-test.sh.

## Facts

- out/.locks.log 12-03 10:02 → 12-04 10:03: lane2 held 1.4 h (6%); main gate held ~21 h.
- rf-clocks' scratch scripts under `locked.sh gate` (no count): waits 70–14977 s for 1–270 s holds.
- replay-at: ~70 rf-bisect builds/day; 79 of 85 keys are branch commits (full A/B B sides).

## Rollout

Worktrees keep their own tools/ copy until they merge master: old copies still queue meds on main only and let
undeclared commands through.
