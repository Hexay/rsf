# gatherfarm handover (2026-11-21, after fix-gatherfarm41)

Worktree /srv/agents/work/rf-gatherfarm2 (on fix-gatherfarm41; out/ symlinked). Goal: gather, farm, metabolism,
join/subscription and frame-clock parity with vanilla 26139947 in window replays; real ports only.
Facts live in docs/net/REPLAY.md § Frame grid, § Joins, § Groups; docs/server/METABOLISM.md; docs/server/FARMING.md.
Passes 1–41 in full: `git log -p -- research/gatherfarm-handover.md`.

## Start here

- Work comes from `task port:queue -- --ready` (callees first); ai, vehicles and electricity first.
  Divergence hunting only for a regress entry that blocks the merge wave.
- Each fix branch starts from origin/master, never from the previous fix branch; bigger branches; they land in
  batched merge waves. Measure progress with `porttags progress --merges`.
- First: get fix-gatherfarm41-pin into the next wave (Live queue 1). Then the life story port (item 2).

## Tools

- `replay joins <run dir> [--ids]`: per-join update frames, entity counts, groups (`id+t gGROUP[layer:x,z] ^parent`).
- `replay groups <run dir> [--steps V,O | --passes]`: one-sided sends by prefab; budgeted step pairing; ours'
  subscription passes vs vanilla's per viewer (REPLAY.md § Groups).
- `replay probes <window> --ent/--t/--fn`, `statediff --ab`, `firstdiv` A/B, `replay randdiff` (REPLAY.md § Which tool).
- Grid trials: entry flag `frame_grid = true` under `[replay]`; `RSF_REGRESS_FRAME_GRID=1` = grid on all entries;
  `+rsf.framegrid 1` on one run. Compare against a same-code base run, never an older trial file.
- Watch fields `lifeStory.secondsAlive|secondsSleeping|secondsWilderness` (watch/player.rs, on fix-gatherfarm41 until it lands) for life-credit frames.
- `botfarm --save F.sav` boots vanilla from a window.sav (.map beside, bigmap name).
- Repro for leave credit: `data/repro/leave-credit.txt` + `data/probes-leave.toml` (run out/botfarm/repro-gf39/r1).
- Scratch scripts (tmpfs, may vanish; copy what you need to out/):
  SCR=/tmp/claude-1001/-srv-agents-work-rustframework/6c225397-120f-4980-bd14-0b60e315c225/scratchpad
  - `$SCR/gf41/`: terroff.py, duepair.py, frameof.py (which vanilla frame a wall stamp falls in), gridcmp.py, trial.sh.
  - `$SCR/gf30/`: divset.py A B (actions diverging in one run only), gridcmp.py, switchviewers.py `<tap> <run dir>`,
    passgap.py / gapcmp.py (switch→pass phase), posruns.py / runend.py (position-tick runs), ttwall.py, pinoff.py.
- Run dirs in use: out/gf41/ (grid-t1-{base,new}.txt terrain trial; grid-t2-{base,new}.txt life story trial;
  `*-t2{,base}.sd.txt` statediffs of the 12 worse entries; hurt-chainsaw-s25-w{before,after} watch runs);
  out/gf35/ (grid39.txt / grid39base.txt last same-code grid trial; full37/free37 grid-vs-free).

## Live queue

1. **Land fix-gatherfarm41-pin** (= fix-gatherfarm41 tip 01ec6899, origin/master merged at 1324b5c9; not on master).
   Port c390b5a0: pinned terrain checks run on their ClockTap frame's step on the stepping grid
   (`terrain_gate::frames`, `grid::steps_frame_of`); deaths4-corpseorder-s8 opted into the grid (34→22 differ,
   state 159→68). Pending accept 08e2033c: msgs-holster-s36 state 241→243 — player 38493's terrain kill now on
   vanilla's recorded check frame (tt 51.39028), exposing item 2's one-frame life credit lag (previousLife
   163.58467 vs vanilla 163.58858). Same-code all-185 trial: 1 better, 1 worse (that one). If the wave moves
   other entries, A/B them against a base binary before accepting.
2. **Port the ServerUpdateParallel order for LifeStoryUpdate** (vanilla: Net.sv.Cycle, then LifeStoryUpdate(dt_k),
   FinalizeTick, ValidateAgainstTerrain; ours credits dt_k at the start of step k+1). WIP on branch
   wip-gatherfarm41-lifestory (3f55d3b5, not for merge): `life_story::update` after dispatch on its own cursor
   (`frames::hand_out`, `Started::LifeStory`), new lives seed `first_frame` from the frame now falls in.
   Rebase it onto origin/master as a fresh branch; `git merge wip-gatherfarm41-lifestory` brings the code.
   Trial vs 8072b83d: 55 better, 12 worse (out/gf41/grid-t2-*). Before landing:
   - Group A (8: ai8-roam2, deaths-helispawn-s21, loot-countdown, metab2-posy-s24, events27-halloween, life5-tod,
     corpse-gather-s1, hurt2-helikill-s1): previousLife +1 frame. Ours kills one frame late after a long frame
     (loot-countdown: vanilla Die in frame 408.01993, ours +17.01 ms; corpse-gather 22877: repel tick 72.717 vs
     frame 72.692). Start at the hit/damage chain after a hitch frame (turret ticks are already tt-keyed);
     `$SCR/gf41/frameof.py`.
   - Group B (4: hurt-chainsaw-s25, inv4-droplos-s21, inv5-weaponmod-s30, mount-dpvshallow; short sleeps at the
     window open): one frame dropped near a join/wake step. Start at hurt-chainsaw 36224
     (out/gf41/hurt-chainsaw-s25-w{before,after}: base credits two frames at vt 1186.3217, WIP one).
   - Opt-in entries going PASS→FAIL (ai8-roam2, deaths-helispawn-s21, loot-countdown, metab2-posy-s24, +1 each)
     block the wave: fix group A or accept with the measured frame per entry.

## Parked (hunt-era, one line each)

- Grid default flip: REPLAY.md § Frame grid lists the remaining grid fails; rotport-canrotate-s36 and
  inv4-partialname replies straddle an action boundary (send time vs boundary).
- Sleep-frame class: corpse-gather 22912 currentLife −3.9 ms in both placements; needs a vanilla watch.
- proj2-pitchsetter 8 Hz drift (subscription pass phase); exposed viewers' pass phase off ~1.1 s
  (mutate-r4 conn 2, deepsea conn 1); deaths2-npchits-s9 conn 2 GroupLeave 1.0 s late.
- Subscription pass split (vehicles-gunpairing user 0 at 7.458): not reproducible on repros; don't pin it.
  Real fix = ClockTap `subs` records (TODO in tools/replay/src/sub_passes.rs).
- Group switch pins on frame captures: needs the pins-clock ↔ Time.time warp first (tried 008f6837, reverted).
  Rejected pins (gunpairing 11/42, ramupdate 4/28, combat-kill-s3 6/18) and gunpairing user 3's third switch.
- Turret fire cadence: turret-flap-s12 client_firegun ~70 ms early.
- frames-siege-r2 first batch: left = map markers + unsaved roots not in `pin_live::ROOTS`
  (shreddable_pickuptruck, ItemPickup, NPCDwelling, MagnetCrane, workcart).
- vehicles2-horseupdate trash-pile rows (loot/spoil clock shift); vehicles3 balloon 4× health (decay tick
  missing on the dormant path).
- hackcrate-loot / proj2 DoPlace rejected rows ("Cannot build this close to …"): deploy line.
- Pins lack vanilla frame indices (`unhide_entering` 10 ms LEAD stands in); shared with STEP_STAMP_LAG.
- Unported, noted by this line (take via port:queue): `BeeSwarmAI` (gather/tree_addition.rs), `BuryLeftoverItems`,
  `InVerifiedSafeCombatZone` (combat/drop_loot.rs), honeycomb loot pin from the drop.

## Done (one line each)

- 8–30: farm/spoil/metabolism/TOD/curve ports, join EnterGame and subscription budget fixes (git history).
- fix-gatherfarm31: BasePlayer.MovePosition's NetworkPositionTick tail; vectors data/vectors/server/position-tick/.
- fix-gatherfarm32: sub_passes chain send to send; `botfarm --save`; subscription split parked.
- fix-gatherfarm33: UpdateNetworkGroup invoke fire frame pinned (`group_switches_by_user`, `group_pins::invoke_due`).
- gf34 / fix-gatherfarm34: save gap's end part after the mark (`EndSave::end_gap`); frame_origin is not a frame instant.
- fix-gatherfarm35: per-entry grid; NetworkPositionTick six-send tail decides the 17.93 reschedule.
- fix-gatherfarm36: ballista tick pins due anywhere in the stepped frame (`tick_pins::due_now`).
- fix-gatherfarm37: probe re-split (`probe_resplit.rs`); grid default reverted, opt-in per entry (7562e27b).
- fix-gatherfarm38: hurt pins on the physics step's fixed time (helikill grid 69→44).
- fix-gatherfarm39: a bot's leave on its DisconnectReason's frame (`grid::at_time(tt)`); 11 entries opted in.
- fix-gatherfarm40: corpseorder straddle measured; its 55 ms offset hypothesis was wrong (gf41).

## Gotchas

- `admission::grid_after` (entity/admission.rs:92): look the phase up at `t` (i/2 ahead) only for a player
  joining dead (`RECEIVING_SNAPSHOT` and not alive). Doing it for every player switched 10 s drift segments one
  update early (metab2-posy-s24) and moved alive rejoins (netvis-reconnect); doing it for all joiners still
  moved netvis.
- A per-life life-story cursor kept across steps goes stale while the player is unsubscribed (tried, 6 worse).
- The `regress run` child's stderr is dropped: debug output goes to an env-gated file.
- out/gf35/grid38.txt is not a same-code baseline (probe deltas from code drift).
- Vanilla MovePosition probes are capped at 40 per wall second (probes.auto.toml): their ~1 Hz bursts are not cadence.
- Time.time lags wall in botfarm windows; anything keyed to recorded frames needs the warp (memory time-time-lag).
- out/regress/<entry>/last-* may be another agent's run: pick by your own server.log/mtime.
