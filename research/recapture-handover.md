# Recapture handover (round 10, fix-recapture, 2026-12-08/09)

Rounds 8-9: git history of this file (round-9 head d1560fdb9).

## Goal and scope

Record vanilla's timing (ClockTap `frames` runs, `needs`, `occl_seen`) instead of inferring it, by recapturing entries
that have no `frames`: out/clocks/needschain.txt (`no-needs`, `broken`) plus fix-clocks' gridderive-d58 list
(out/clocks/gridderive-d58.txt, ranked by placement-only frame-grid sensitivity) and fix-metabpin's 11 (no ClockTap
`inventory`). Main's 2026-12-09 switch (research/audit-2026-12-08.md): det-vanilla scenarios become the yardstick; the
6-bot hunt-1 windows and the repros are HELD until fix-det reports on det vanilla on bigmap.
**Ended 2026-12-09 (review cut to det scenarios): wall-clock recapture work stops with this push.** The held work below
is a record only; pick it up only as det scenarios.

## What landed in this push (82 new entries, no old entry touched)

- Where: 80 in data/regress-framed/ (on demand: `RSF_REGRESS_SET=data/regress-framed replay regress run|pin`,
  REGRESS.md § Framed set; outside waves/A-Bs). 2 in data/regress: dropmove-eggs-s35-rc, clocks3-loot-s30-rc, the
  only twins with fns no other entry hits (ComputerStation.StopControl, Networkable.SwitchSecondaryGroup,
  SamSite.HasAmmo; out/recapture/newcov.txt). Main: the 82 cost +60% gate time (2866 s vs 4789 s for 263), and add
  3 fns in total.
- Twin cost: ~1.9x its old entry. Not calldiff probes (61 calldiff twins 36.0 s, 4 probes.auto -rc 34.1 s, t1 31.2 s):
  the recorded ClockTap windows themselves.
- The 65 -rc were re-pinned on a5ffd41e5 (fix-heal, birthday items): mean state≠ ~800 → 66 (repin.log).

- 17 `<old>-t1`: fix-clocks' 12-04 captures out/botfarm/t1-<old>/s1 (frames + needs + terrain, no occl_seen),
  pinned as-is on fix-clocks' word. Only 3-bot windows: hunt-1's 4 (building-demolish-s1, social-relationships-s2,
  vehicles-gunpairing, vehicles-ramupdate) ran 6 bots, so their 3-bot t1 captures were NOT pinned.
- 65 `<old>-rc`: this round's captures out/botfarm/rc[N]-<old>/s1, master tap (5cf938740 / c1efb9846) with
  RSF_TAP_OCCLSEEN=1, bigmap 2026/2000, 3 bots. Shared windows pin one twin per old entry (same run):
  combat5-flame-s26 + vehicles3-deepsea (hunt-7/s26), netids-containers-s30 + wtimers-lootunsaved-s30 (hunt-10/s30),
  corpse-gather-s1 + hurt2-helikill-s1 (hunt-11/s1).
- Hunt window n → template (n-1)%5 of gaps,auto,mutate,siege,reach, `--seed n` (s1 seed n+1), bots = the old toml's
  moderator count. A fresh window of the template, not the old window (coverage-steered hunts can't be re-run).
- Probes: probes.auto until inv3-pickupeat-s13; from rc-inv3-pickupeat-s13 on, out/recapture/probes-rcnr.toml
  (probes.auto + fix-calldiff's recapture-probes-noreads.toml, frame = true; mergeprobes.py) with fix-calldiff's tap
  files (ProbeConfig.cs/ProbeTap.cs frame stamps, det A/B by fix-calldiff) and RSF_PROBE_MAX_MB=3000.
  Without calldiff probes: alloweditems-bait-s10, combat6-fire-s28, dropmove-eggs-s35 (rc2), items-woundsave-s32.
- Birthday: every -rc capture is dated 2026-12-08/09, inside PlayerInventory.IsBirthday (Dec 7-16): vanilla gives
  cakefiveyear + partyhat on each spawn; ours does since fix-heal (a5ffd41e5), which the re-pin used. Captures made
  Dec 7-16 replay right only on a binary with fix-heal.

## Pacing checks (pace.py: ClockTap frames dts)

- Full calldiff set (587 fns, reads included), dropmove-eggs-s35: mean dt 11.1 vs 4.23 ms, p99 60 vs 8.9, 8.0k vs
  28.5k frames, probe.jsonl 493 vs 23 MB. Rejected; hot reads IsDead 717k, GetParentEntity 405k, HasPlayerFlag 295k.
  That capture (rc-dropmove-eggs-s35) is distorted: never pin it.
- No-reads set (400 fns), inv3-pickupeat-s13: mean 6.00 vs 5.99 ms, p99 22.5 vs 18.6, >20 ms 1.3% vs 0.9%,
  118 vs 24 MB. Accepted (main, fix-calldiff). Control capture rc2-inv3-pickupeat-s13 (probes.auto) not pinned.

## Retirements (main approves; nothing deleted)

out/recapture/retire.txt (retire.py: the old note's CamelCase tokens that name fns in the old coverage.json, hit by
the twin?): 9 COVERS, 30 GAP, 43 NOKEY. Fresh windows rarely repeat the old divergence class, so the default is keep.
Earlier per-class check of the t1 set: out/recapture/keys-a.txt + keycov.py.

## combat-kill-s3 (not pinned)

Needs the 3 flood / 4 state kick mix (fix-readyflood) and close ticks. Old window: 6 bots. rc/rc2 (3 bots, wrong
count): 1 flood + 2 / 1 state. Next: BOTS=6 batch2.sh combat-kill-s3 3 (held with hunt-1).

## Held work (ready to run, scripts: out/recapture/scripts/)

- 6-bot hunt-1: `BOTS=6 batch2.sh combat-kill-s3 3 building-demolish-s1 1 social-relationships-s2 2 vehicles-gunpairing 4
  vehicles-ramupdate 5`.
- repro.sh: ai13-herdkick-nav (RSF_TAP_NAV=1, data/probes-herdkick-nav.toml: + SetDestinationWithParams / CalculatePath,
  5x animals.txt, r4), vehicles3-horsedecay (data/repro/idle.txt, 135 s on 10+ min uptime).
- repro2.sh: clocks2-vending-r1 + livestock-herd (idle60.txt), clocks3-relations (relations.txt, up --bots 3).
- Those three data files are untracked in rf-recapture (not committed until the held runs happen).

## Mechanics

- Worktree /srv/agents/work/rf-recapture; clone /srv/agents/work/rust-builds/26139947-recapture (port 29620);
  binaries out/recapture/bin (5cf938740 + libsteam_api.so); tap out/recapture/tap-bin.
- batch2.sh (BOTS, PROBES env) under `locked.sh vanilla … locked.sh gate` with LOCK_ENTRIES=1: since fix-capturelane
  (c1efb9846) a one-vanilla `botfarm --run` takes the gate's small lane (captures went from ~1/h to ~10/h).
- Pins: pin.sh from the private cwd out/recapture/pcwd (own out/regress), master's replay (replay-at HEAD); new names
  copied into shared out/regress (cp to .tmp + mv). Re-pin: repin.sh from pcwd2 (data -> the worktree's data, so
  the tomls land in place; `regress pin` refuses an existing toml, so it removes it first).
- Gotcha: pcwd's data/ was a copy taken at 5cf938740, so the first pins replayed on stale data; pcwd2 links the
  worktree's data instead.
- Logs: out/recapture/{q1,q1a,q5,pair,pair2}.log (one line per capture with frames/needs/occl_seen/kicks),
  pins-{t1,rc,q5}.log (pin lines), log/ (per-run botfarm logs).
