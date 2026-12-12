# Gate line handover (v2 merge path, 2026-12-12)

Plan: research/porting-workflow-v2.md. Rules (user, 2026-12-12): wire-exact merge bar; internal-only moves are
tracked items; fast gate ~10 min after the build, nightly covers the rest; unattributed failures rerun on base and
quarantine; gate priority over agent builds. Line numbers are at the branch tips named below.

## Shipped
| milestone | branch @ sha | state 16:40 |
|---|---|---|
| M1 ship order | gate-ship-order @ da494121c | landed |
| M3+M4 judge/quarantine | gate-wire-judge @ e846e6b37 | landed (bootstrap wave 115234) |
| M2 gate priority, admission | gate-lock-prio2 @ ed8f78bf0 | landed |
| M5 fast gate | gate-fastgate @ a26caeb3c | landed (0b2b182f7); not enabled |
| M5b sample cap | gate-fastcap @ 363c703ce | queued |
| M6 nightly | gate-nightly (this branch) | timer not installed |

## Where things are
- tools/ship.sh:6-16 header: order is quickcheck → prepush → (--det A/B | --vector) → trailer commit + re-prepush
  (seconds: cargo stage keyed on tree) → push. :41-49 a branch in the running wave stops; a queued one re-ships under
  its name (SHIP line says re-queue). :136-139 with out/fastgate/enabled, the push queues itself.
- tools/wire-judge.py:19-36 classes: state≠/probes≠ internal; anything else (differ, unmapped, kicked, cause, prefix,
  unknown) wire. :64 `track` writes/extends data/tracked/<entry>.toml; :97 `quarantined` lists open quarantines.
- tools/wave-judge.sh:2-10 per failing entry: QUARANTINED → skip; INTERNAL → `--accept` + tracked item;
  FAIL with no branch touching its toml + base binary fails too → UNATTRIBUTED quarantine; else FAIL.
  docs/net/replay/WIRE-JUDGE.md is the format.
- tools/merge-wave.sh:253 calls it before attribution; :49 `untrack` clears tracked items of a failed/retried wave;
  :302 ratchet commit adds data/tracked. Attribution moved to tools/wave-attribution.sh.
- tools/locked.sh:42 WAVE_PENDING_SLOTS default 0: a pending gate (built, regress queued/running) grants agents no
  local build slot; remote stays open. docs/net/LOCKS.md § Gate priority (history), § Admission.
  tools/lock-lib.sh holds the queue queries; tools/build-admit.sh caps new --slot worktrees (4 local + 1 remote waiters).
- tools/fastgate.sh: one branch, wave lock, detached origin/master in FG_ROOT; prepush, build, sample, regress
  --update, Regress-Accept, wave-judge, ratchet, archive, push master + ballista, delete branch. --dry: no lock,
  priority, marks or push. tools/fastgate-queue.sh: queue/daemon/enable; infra FAIL disables, wire FAIL dequeues.
  docs/net/replay/FASTGATE.md (switch-over steps at the end).
- Sample cap (gate-fastcap): tools/ab-needed.sh --cap S <times> → tools/sample-cap.py (docstring: ranking 1/reach
  per covered changed tag, ALWAYS kept, wall = sum*1.12/jobs). fastgate.sh:77-87 picks the newest full regress for
  times; :118 appends out/fastgate/capped.log `<landed sha> <branch> <entries>`.
- tools/nightly.sh: copy of itself, detached worktree (NIGHTLY_WT, default ../rf-nightly), replay-at remote-only,
  full regress; :51 suspects() reads capped.log; :70 NIGHTLY_BISECT_MAX=5; :71 regress-bisect; :85-97 tracked
  items + accept shipped as nightly-<stamp>. tools/systemd/rsf-nightly.{service,timer}; docs/net/replay/NIGHTLY.md.

## Measured
- Ship-order audit: prepush test FAILs found after the A/B: 11 stops, 521 min (median 38.8 min each).
- 12-1x waves: 132 internal FAILs vs 85 wire FAILs. Dry judge: 053154 → clans-roles-s18 UNATTRIBUTED (differ 50>48,
  base fails too); 075928 → livestock-spawninit INTERNAL (state≠ 73→79). Both now in data/tracked on master.
- out/.locks.log since 12-01: 690 agent build grants (93 build-h) inside wave regress holds; 0 after M2.
- Fast-gate dry runs: docs-only 1 s; fix-horse-known and fix-markerrot each picked all 306 (shared fns), regress
  1095 s / 1121 s. Cap on fix-markerrot: 118 kept, est 600 s.
- Nightly --dry on 0b2b182f7: regress cached (7.8 s), 1 failing = clans-roles-s18 (quarantined, skipped).
  out/nightly/20261212-163509 is the first "previous nightly" a real run bisects from.

## Open / for main
- Enable fast gate: wave-daemon stop → `tools/fastgate-queue.sh enable v2` → `start` → re-add pins (FASTGATE.md).
- Install timer: `cp tools/systemd/rsf-nightly.* ~/.config/systemd/user/ && systemctl --user daemon-reload &&
  systemctl --user enable --now rsf-nightly.timer`. Buildbox ssh works from a non-interactive shell (key file).
- det-repin-test: 3 FAILs on master at 0b2b182f7 (fill regression / no stage / clean fills), not from the gate line.
- Agents on new locked.sh wait out a wave's regress for local builds (M2's own ship waited 20 min): by design.
- A fast-gate dry run without priority still queues for the gate and can make the daemon log GATE-FIRST.

## Gotchas
- A worktree's prepush uses that worktree's tools/locked.sh, not master's.
- worktree-add --slot refuses while any process has cwd in the slot; remote-build probes leave an ssh mux
  (`rbuild-*[mux]`) there. Kill only your own by pid.
- wave-tools-test takes ~20 min; background it, no timeout. One sourced part: copy its check()/$wt/$d frame.
- Local branch gate-lock-prio2 in rf-slot-gate has a stray unpushed merge (29f241972); origin's is the shipped one.
