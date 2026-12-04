# fix-thinslot handover (2026-12-04)

Goal: local lock budget fits the session scope (MemoryHigh 46 GiB) after the 04:37–08:35 thrash.

## Result

- Cause (out/.locks.log): not thin slots. Three lto=off rsf_server rustcs (rf-clocks, rf-car-sim,
  rf-livestock-tapA) took all 3 heavy slots at 04:38 and held them 14064–14203 s, beside a med-65 gate hold and a
  small-lane hold. rf-bisect's thin rustc sat in `.thin.lock` waiting for heavy the whole time (no memory).
- Change: HEAVY_SLOTS default 3 → 2 (tools/locked.sh); an rsf_server check/clippy now holds the last heavy slot
  shared (tools/rustc-wrap.sh), so the box runs 2 codegen rustcs or 1 + checks. Budget table and rejected options:
  research/speed/build-memory.md § Budget.
- Tests: tools/wave-tools-test.sh (HEAVY_SLOTS=3 thin cases kept under an explicit export; 3 new check cases).

## Facts

- out/.locks.log 12-01 16:00 → 12-04 09:00: heavy at 3-concurrent 4.4 h total, ~3.9 h of it the thrash.
- Thin concurrency over 36 h: 2-at-once 4.6 h, thin waits 0.4 h total.
- Scope at 12-04 09:05: shmem 5.4 GiB (/tmp tmpfs), two thin rustcs 11.1 + 9.4 GiB at 30 min.

## Rollout

Worktrees run their own tools/ copy until they merge master; old copies still see 3 heavy slots and free
checks. A shared placeholder hold on out/.heavy3.lock (`flock -s`) limits old copies to heavy 1–2 without
blocking their thin rustcs (those take heavy 3 shared too). An exclusive hold would block old thin rustcs.
