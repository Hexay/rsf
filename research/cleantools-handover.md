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

## Round 2 (main's calls)
- Full A/Bs prefer the remote gate while its probe passes, local slot as fallback (locked.sh `prefer`; RBUILD_PREFER
  overrides). Buildbox busy 62 of 162 h (union of remote build + remote gate holds, 12-01..08); the probe already
  refuses while a remote build runs, so no remote rsf_server rustc overlaps it.
- Deleted replay-gate.sh + `task gate`, all 14 .ps1 and their pwsh tasks (+ raknet:interop, Windows DLL path);
  `tap`/`truth`/`m2:sav` now run their .sh; RUST_SERVER_DIR defaults to /srv/agents/work/rust-builds/<build>.
- slot-test.sh + lane-test.sh folded into tools/slot-lane-test.sh (sourced by wave-tools-test.sh, ~50 s; the
  old-version demonstrations dropped, current-behaviour assertions kept).
- Prepush build stage measured (rf-cleantools, rsf-server touch, gate package set, 2 rounds): now (replay+botfarm+
  porttags, then test-build) 38/38 s; porttags only then test-build 34/39 s. rsf-server's lib is the shared cost, so
  no saving; build-stage-only catches in 14 days: 0 (wave199's E0599 is an rsf-server lib error test-build hits too;
  the rest GC'd incremental dirs or an OOM). Left as is.
- tools/fidelity/selftest.ps1 kept: porttags select counts any tools/fidelity file as replay-linked (ALL).
- For fix-cleandocs: docs still naming deleted .ps1/replay-gate: ANTIHACK, archive/spike/*, FIDELITY, HEADLESS-CLIENT,
  CORPUS, design/BOTFARM, BOTFARM-RUN, CAPDIFF, REPLAY, TAP, replay/HOW-IT-WORKS, PHYSICS, PROTO-PIPELINE,
  COMBAT-RECORDINGS, METABOLISM-PLAYER, OCCLUSION, SERVER-WORLD, LINUX-INSTALL, TRUTH-EXTRACTOR. Code comments
  (botfarm cfg(windows) pwsh paths, Cargo.toml:44 replay-gate) left: changing them selects an A/B.

## Left for main (see the report)
- Gate wait for small A/Bs, wave gate wait, replay-gate.sh, Windows ps1 stack, slot-test/lane-test,
  prepush build stage building replay+botfarm.
- tools/replay-at.sh:3 still names merge-verify in a comment (replay-at is off-limits to this line).
