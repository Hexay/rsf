# cleantools handover (2026-12-08)

Measured from logs only (out/.locks.log, out/coord/logs/wave*.log, out/merge-wave/*/build.txt, agent prepush logs);
analysis scripts were scratch-only. Window: 7 days to 2026-12-08 (locks log ends 12-05: agents paused).

## Cut
- Prepush drops the `clippy-features` pass (rsf-server `--features physx,steam`): fixgate `--cargo` clippy level
  1 = clippy, 2 = + features (wave/fixgate default). 14 days: 150 prepush runs, p50 140 s, 12.8 h of build lock,
  0 failures; its only failure anywhere (wave 20261202-102309) was a GC'd incremental dir, not a lint.
- bin-prune keeps the last 48 wave heads (was 8): regress-bisect rebuilt 273 replays 12-01..05 (48 h build lock,
  28 h queued) because the archive covered under a day of master.
- Deleted (no caller, no log use in 14 days): merge-verify.sh (merge-batch → merge-wave only), actdiff.py,
  statemoves.py, regress-causes.py, replay-with.sh, npc-world.sh (duplicate of `task npc:world`).
- Taskfile: dropped proto:demos, replay:m5, capcheck:real, capdiff:real, m2:ref, m2:vanilla-test, tap:session
  (Windows paths, pwsh or out/ data absent on the devbox; no doc names them).

Checked: tools/wave-tools-test.sh fixgate/prepush/bin-prune cases pass; ab-needed: skip (tooling only).

## Left for main (see the report)
- Gate wait for small A/Bs, wave gate wait, replay-gate.sh, Windows ps1 stack, slot-test/lane-test,
  prepush build stage building replay+botfarm.
- tools/replay-at.sh:3 still names merge-verify in a comment (replay-at is off-limits to this line).
