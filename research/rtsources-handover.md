# fix-rtsources handover (2026-12-09)

Task: audit every vanilla read of a realtime/wall source (realtimeSinceStartup, unscaledTime, TimeEx,
DateTime.Now/UtcNow, DateTimeOffset, Stopwatch, Epoch) against ours under `rsf.lockstep`, which
must match tools/tap/src/DetClock.cs (fix-det). Fix ported sites on the wrong clock.

## Result

- Table: research/rtsources-sites.md (every vanilla caller → ours' site → verdict).
- Fix commit 34d39b83e; proof commit carries AB-Entries + Regress-Accept.

## Clock domains (ours, lockstep)

- `Time.time` = `determinism::start::time` (fixed time inside a fixed step, else `start::frame_time`).
- `start::frame_time` = frame's Time.time, never fixedTime (epoch_now, timeBorn).
- `realtimeSinceStartup` = `sim::realtime` = time + RealTimeSkew (3600 in lockstep, rt_steps pins otherwise).
- AntiHack's stamps (violations, admin cheat, in-air): `entity::antihack::clock` = realtime.
  move_to / teleport keep SimTime (group update clock); `lastTickTime` is Time.time.
- `Time.frameCount` (det) = `start::frame_count` = 1<<24 + frames since start; used by the terrain
  timeslice only so far.
- lockstep `rsf.epoch` = LOCKSTEP_EPOCH + LOCKSTEP_REALTIME + clock.time (persist::init reads it at boot).

## Sites changed

- craft/update.rs, persist/player_disk.rs: ItemCrafter on realtime (Save already was).
- entity/antihack.rs (+ tick, player_misc, player_flags, planner, ragdoll): antihack::clock.
- persist/mod.rs epoch_now, combat/respawn.rs born: start::frame_time.
- io/mod.rs clock(): realtime (AppIOEntity.GetBuildingPrivilege).
- vehicle/car_px.rs: CarPhysics lastMovingTime on realtime.

## A/B (out/ab-runs/20261209-133850-1095480, 263 entries, 9 changed)

- ai9-bears: accepted. Capture's per-frame realtime can't carry the mid-frame stamp/check reads;
  the 2 s UsedAdminCheat window is read at 2.00066 s (rt_steps skew 38.392..38.450), one tick early.
  exp1 (antihack on SimTime) passes; exp2 (realtime on SimTime) fails → skew, not fixed step.
- ai10-critters-mt: better (differ 2→1, state≠ 17→16).
- crafter end-save diffs, B vs vanilla (A in brackets): life6-lifeclock-s2 1.677475 vs 1.6785736
  (−97.55); clocks3-loot-w8 −4.895935 vs −4.8948364 (−31.91); antihack3-vineterrain-s32,
  combat7-woundedhold-s7, inv3-corpseuids-s8, occlseen-hunt-s2, social2-demolish-s30 all ≤0.094 s
  of vanilla.
- det: det-ai-short / det-gather-nodes, A = fix-det f6395052b, B = A + fix-rtsources
  (worktrees rf-rtdet-a, rf-rtdet; toml from df9c79f40; det-build.sh for replay-physx). Identical: det-ai-short prefix 0/481, 2353 state≠ (pin 2361);
  det-gather-nodes prefix 0/1001, 2406 state≠. The lockstep det prefix is capped by gaps 3b/13 below.

## Open gaps

- Facepunch.Unity indexed by rsre since fix-rsreunity; its sources (Epoch.Current, RealTimeSince/
  Until operators) are in the table: every ported caller reads epoch_now / realtime (ok-ep, ok-rt).
  The shared out/decomp/26139947/index.json is re-snapshotted (`--no-source`) once it lands.
- DateTimeOffset.UtcNow/Now (det gap 3b): ours has no lockstep clock for it.
- Time.frameCount (det gap 13): only the terrain timeslice reads start::frame_count;
  clocks/mod.rs:165 terrain_checks pin could become the formula. ItemModConsumeChance seeds from it.
- Calendar gates under det (2026-01-01, Thursday): AdventCalendar, RaidWindow, WipeTimer unported;
  Halloween/XMas are convars; IsBirthday false, no caller.
- `unwired` (13) / `wall` (56) rows: ported but not yet reading a lockstep clock, or deliberately
  wall (Network, Steamworks, Fleck, Rcon, Clans keep wall time under DetClock).

## Regenerate

out/rtaudit: callers via `task rsre -- xref 26139947 callers '<T::M>'` → *.txt; then
`python3 sites.py` (sites.tsv), `classify.py` (classify.tsv), `asm.py` (sites-asm.tsv),
`table.py` (rtsources-sites.md). Port tags are scanned over all of crates/, not just rsf-server.
table.py forces Network.* to wall (namespace ambiguity).
