# calldiff + det-loop + stepdiff handover (fix-calldiff, 2026-12-10)

One line owns calldiff, det-loop and stepdiff. New tool features are frozen (audit-2026-12-10 §3b).

- `replay calldiff`: the first port-tagged call where ours and vanilla part. See docs/net/replay/CALLDIFF.md.
- `task det-loop -- pass|board`: board `out/det/board/<sha>.tsv` plus ranked queue `out/det/queue.tsv`
  (docs/net/replay/DET-LOOP.md). FIX-AGENT-BRIEF § Loop works from the queue.
- stepdiff is a diagnostic, never a push gate (user decision, fix-stepdiff-optional). A push's proof is
  the targeted A/B plus the det gate.

## State (branches)
- fix-stepdiff-optional 0391a5cb1: docs only, stepdiff optional.
- fix-calldiff-frame b4fc7e3fd: the det keying used ours' f−1. Ours' trace `f` is already the det frame
  (probe/when.rs At). det-ai-short matches at offset 0 (4761 matches vs 1955 at −1). Ours' f 0 also
  holds the boot, so det compares from frame 1. Picks made before this name a frame one too early.
- fix-detloop4 f8facc54a: scoped prefixes. report.json `det.subject` (tools/replay/src/det/subject.rs,
  spawndiff/scope.rs) and board columns p_<stream> + subj_*. Board and queue are written by rename.
  The A/B over 5 det entries is byte-identical. Queued.
- fix-detloop5 91115fc1e (on fix-detloop4): `det.subject.stream_shadow`, plus `det.draws_gap` (net
  vanilla − ours draws and the top key). Board columns subj_shadow, draws_lag, draws_top.
  det-loot-vend: shadow at 528, lag 29046, top DoTick/BaseAIBrain.TickMovement 23482.
- The f1 order swap is a start-invoke place key that left out the parent hierarchy (2295 is
  cave_lift_trigger under the bucket bone). fix-emit's eff5785d1 fixes it; I dropped my duplicate.
- Landed earlier: fix-detloop, fix-detloop2, fix-detloop3 (boot rows, after-boot ids-only/call notes,
  the standing install `/srv/agents/work/rust-builds/26139947-det-calldiff` on port 29760; keep it).

## Findings
- Board d1da3f2ee: 0/30 exact, prefix 0/47110. Every entry parts at boot. After fix-bootorder the boot
  divergence is id 21701 (cratemarker, children/spawn.rs:195).
- Subject prefixes on the first entries (the global prefix is 0): det-loot-vend 528, det-vehicle-drive
  527, det-gather-nodes 288 (bandage.entity extra in ours).
- The subject's f527 player-position row is a stream shadow, not a spawn bug. The port draws the same
  structure: RandChild ×10 plus Sample 5 per try (xorshift-stepped census; `scratchpad xsteps.py`
  logic, census s0→s1). But ours enters with vanilla's f440 state: ours' shared stream falls behind
  vanilla's by about F/6 frames. Its owner is the global draws row at f1.
- The FixedUpdateCycle ours-only row is a misplaced probe (it fires in vehicle/engine/mod.rs:140's
  per-frame wrapper). After the keying fix it shows as EXTRA at det frame 1, not 0.

## Next
1. When fix-detloop4 lands: from a clean checkout at that master, `tools/replay-at.sh <sha>`, then
   `task det-loop -- pass` (background it). Compare against board d1da3f2ee per entry, not by totals.
2. After fix-det's re-pin (19 truncated entries plus horse and ballista; it waits on fix-detlive):
   pass again and compare per entry.
3. Route rows: boot → det-phases owners (fix-snapqueue's boot order). Draws@1 (NetworkPositionTick vs
   Bike.UpdateClients) needs a wide re-run.

- Draw-gap owners on det-loot-vend (randdiff per-key totals, ≤f528): emit owns brain TickMovement
  jitter (14.4k) and Gen1 roam/patrol/timer. car-sim owns DoTerrainCheck (−613) and
  AIDriverUpdateLoop (ours-only, +1104). bootorder owns junkpile and RandChild. Mine: bare DoTick
  (1130), RefreshColliderSize.

## Gotchas
- Ship with tools/ship.sh and A/B with `ab-bytes --base`. Never build an A side with replay-at.
- Gate a push on prepush's own exit code (`${PIPESTATUS[0]}`, or rc captured before `| tail`).
  a26f68eec went out with a porttags failure that a pipe hid.
- A new replay file that calls a judge fn needs a REFS row in tools/porttags/src/judged_tests.rs.
- The standalone `calldiff` binary is time-keyed. Det keying is only in `replay calldiff` (run_det).
- Det runs have no `+rsf.detfill`, so unpinned draws use lockstep's one seeded stream. A downstream
  draw row is a real lead only if ours' s0 at it equals vanilla's.
- subject `draws_proxy` (site type) parts early: the BasePlayer chain matches NPC players' draws.
  `sends_conn` shares the global sends' connect-order gap (vanilla conn 0 sends at f0).
- Board verdicts are cached without a run dir, so the board runs `--fresh`. Boot is invisible to
  probes: use det-phases.
- A stepdiff that skipped (`SKIPPED`, 0 ours steps) is `stepped:unproven`.

## Open
- Scratch: out/stepdiff/26139947/BallistaGun.ClampYaw (fix-monooracle may still read it),
  out/det/loop/<sha>/ dirs, worktrees rf-detpass and rf-detloop (remove at the end).
- Still-unfixed calldiff finds from 2026-12-08: the equipOnPickup port (item/give.rs, fix-queue) and
  OfflineMetabolism's ItemContainer.OnCycle (metabolism/offline.rs).
