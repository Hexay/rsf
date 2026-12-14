# fix-gen2fsm handover (push 40, 2026-12-03)

Results and causes: research/ai/gen2fsm.md § Push 38 (and § Push 37, 36); push 39 below.

- Captures: out/botfarm/gen2fsm/r1-r25. r1-r3, r9-r11 wolfsense probes; r5-r8 the -mt sources; r12-r25
  data/probes-herdkick.toml (r16+ carry `herd_blow`; r19 = ai13-herdkick, r17 = ai13-herdkick-bull).
  r21-r25: one up from master 928007b26 (fix-invokeat + gen2fsm5 taps), 5× animals.txt; r24/r25 replace
  r19/r20 (fix-livestock pins them privately as prewin-gen2-r24/r25). herd_blow: r21 13, r22 6, r23 6, r24 4.
- fix-gen2fsm5 landed. fix-gen2fsm6 (push 39): `Agent::loaded` for save-loaded livestock.
- Vanilla: stopped; clone rust-builds/26139947-gen2fsm kept for recaptures (remove when done). Re-up:
  `BOTFARM_REPRO_RUN=gen2fsm tools/locked.sh vanilla task repro:up -- --server-dir <clone> --port 29440 --probes <file>`
  from a checkout at master (capture worktree rf-gen2fsm-cap; remove when done).
- Tap det A/B: <scratchpad>/gen2fsm/det-ab.sh (recreate base worktree rf-gen2fsm-base at origin/master).
- Per-blow check: ours logs `herd blow <owner> → <target>: hit|miss` (server.log DEBUG); vanilla's from
  probe.jsonl SenseComponent.Hurt rows ±0.05 s of each `herd_blow`.
- First sends vs vanilla: <scratchpad>/gen2fsm/possend.py (tap.jsonl vs ours.jsonl bytes), firsty_ids.py.
  Compare f32 bytes, never `sav near` text (its decimals fake 1-ulp moves).

Push 39: livestock's first send at a re-sampled y.
- SaveRestore.cs:261 spawns before :301 RustNavigation.Load; RustNavMeshAgent.cs:1398 OnEnable binds nothing
  then; :1520 RebindAgentsAfterNavmeshSwap = TryBindNavmesh + ResetPath, no sync; :1607 idle Tick returns
  unsynced. Ours' restore used Agent::new (bind + sync).
- livestock-firstsnap-r4 / livestock-fam-live (private, rf-livestock-pin): ours extra sends 4→0, 2→0; state≠
  65→65, 45→42. Master's critters (ai10-critters, inventory-openlootpanel) already equal vanilla's bytes.

Kick compare (done): r24 4/4 hits = vanilla; r21 8/13 equal (the bear victim is ours' live brain and drifts).

Live wolves on the -mt entries (<scratchpad>/gen2fsm/wolflive.sh: regress args minus `+rsf.wolf.live 0`,
binary 0ce793896, out/gen2fsm/wolflive/<entry>/; wolves 31752-31754):
- ai5-roam-warm-mt: 13-17 of 16-20 states ±0.5 s, first strays at 88-94 s; but state≠ 27 > 26.
- ai10-critters-mt: within its ceilings (2 differ, state≠ 17).
- ai8-hunt-mt: within ceilings (25 differ, state≠ 31). 31754 Sleep→Approach at 9.3 s missing (ours sleeps on);
  31753 strays 5.7 s (vanilla Hurt 4.5 → Flee for howl, ours not hit).
- ai8-roam2-mt: 1 differ (gate 0), state≠ 25 > 23. 31752: vanilla Charge then Approach at 0.7 (a new target),
  ours keeps Charge→Attack; 31754: vanilla Roam→Approach at 14.5, ours never acquires.

Wolfsense recapture r26-r30 (master 51f4324c4, prewin in; probes-wolfsense; r26-28/r30 animals.txt, r29
hunt.txt). r29: wolves 28970/28969 take prey 28855 8 s late (ours 18.9/20.6, vanilla TrySetTarget 10.77/12.73);
wolf poses ≤ 0.3 m off, the prey 41 m out and 2.1 m off the facing line (inside the long-range box on both
sides). Cause: 28855 is pre-window; fix-prewin re-enters its last gen2_state (Idle at -8.0) at the window
start, so every later state is 7.4 s late. fix-livestock found the real loss: a restored montage state (Idle)
doesn't subtract the time already spent before the save (`MontageLoop.remaining`); its fix-montage branch.

Push 40 (fix-gen2fsm7): every animal-on-animal hit skipped the target's Hurt. brain::on_hurt takes `Ai`;
the tick's bite, the invoke's DoDamage and bite::land_due landed with `Ai` lent out (`brain::with_ai` now
puts it back). r27: ours had 0 SenseComponent.Hurt draws; vanilla hurts bear 28849 at 3.40/3.58, 28966 at 3.65.
r27 28967's 7 s divergence is its target, bear 28849: (1) boot pose (fix-seenpose, landed); (2) the Hurt
above; (3) restore seeds the entry row's rot (90.8), not mark_rot (274.3), so the bear faces away and attacks
at 1.5 s not 0.1 (fix-livestock owns it, after fix-montage; mark_pos/rot must reach pins.json first).
-mt after push 40 (master bf3a94d25, out/gen2fsm/wolflive2): unchanged. The wolves' vanilla hurts are kicks from
in-window Cows (12636/12635, bot-spawned at 0.4 s, pinned puppets with no herd_blow rows in the r5-r8 captures):
31753 hurt 4.46 → howl 8.1 wakes hunt-mt 31754 at 9.25; roam2-mt 31752 hurt 8.96 → howl 13.49 → 31754 at 14.58.
Recapture item: the -mt sources with probes-herdkick (herd_blow pins land kicks via livestock/kick.rs; mark_pos
rows also fix roam2-mt 31752, booted at its save pose 3.6 m from vanilla's window pose).
  Rechecked 2026-12-05 on 173578452 (fix-livestock, out/livestock/wolflive). roam2-mt 31752 at 0.7 s: vanilla's
  Charge at cow 12636 (from -4.37) times out after 5 s (wolf.rs Charge→Approach, elapsed 5.0) with the wolf 2.3 m
  from the cow. Ours boots it 0.3 m away and Attacks at 0.2. The capture has no mark_pos, so this is a missing
  input. 31754 at 14.5 s (roam2) and 9.3 s (hunt): the howl from the unpinned kicks above. No code fix; both
  wait on this recapture. The recapture also picks up gen2_state `speed`/`damp` (HerdTap, fix-wolfacq): a
  restored moving animal (ai14 26443, -mt wolves) starts at vanilla's currentSpeed, not from rest.
ai14-wolfpack on 173578452 (restore-pose, montage in): the wolves Attack now. 26442/26444 match vanilla within
0.1 s to Flee; 0 strays. With `via` (rsf.ai.trace, fix-wolfacq 8f2e40baf): Combo circle → Flee comes through
unconditional end/fail transitions (Combo circle ends → Charge fails to path → GoLast → Flee). Vanilla's 26443
does it at 7.64 too. Ours' 26443 Attacks 0.5 s late (6.63 vs 6.13), so its circle ends at 8.65 and its Charge
paths. Cause: at t=0 it is 3.4 m (≈0.38 s at speed 9) short of its start mark_pos (-49.81, 12.88, 323.37).
restore.rs `mark_pose` keeps a walked agent's pose (the mark is 0.7 s after the save).
Cause (2026-12-05): speed 0 at restore. walk() replays 551 frames (125.057 → save 127.248) and covers 15.7 m
(avg 7.2 m/s) from the warp at speed 0. Vanilla covers entry → mark (25.6 m in 2.89 s, 8.9 m/s), so it
entered Charge already at ~9. The save → mark live ticks run at 9 and are fine. Missing input: HerdTap's
gen2_state rows had no agent speed. fix-wolfacq adds optional `speed`/`damp` (currentSpeed, dampVelocity) to
HerdTap's gen2_state; restore.rs `seed` sets them after the warp when present. Old captures are unchanged
(26443 stays 0.5 s late until the recapture).
Taken as (a') 2026-12-04: recapture r31-r35 didn't reproduce the cow-wolf fights, so the -mt kicks stay unpinned;
(b) live in-window livestock is queued with fix-livestock. r31, r33-r35 deleted; r32 pinned as `ai14-wolfpack`
(staged in rf-gen2fsm-pin: data/regress/ai14-wolfpack.toml + out/regress/ai14-wolfpack; store install, docs/net/replay/MERGING.md § Regress installs).
On bf3a94d25: 0/14 differ, 0 probes≠, 60 state≠ (ceiling 60, others 0). Gap it shows: ours' wolves 26442-26444
loop Charge→Approach (elapsed 5 s) and never Attack; vanilla attacks at 5.5-6.3 s, 26358 hurt 3× vs 0 in ours
(out/gen2fsm/aicmp-wolfpack.txt). Cause: the wolves' target until 5.9 s is 26347, a restored Flee animal ours boots
at its save pose (3.6, 2.2, 366.6), 90 m from its start-2 mark_pos (-60.0, 20.3, 306.4); vanilla's flees past
26358, so the pack retargets and bites it at 6.1 s. Ours' wolves chase 26347 east. Restore-pose (fix-livestock)
should close it; ai14-wolfpack is its check (out/gen2fsm/senspos.py <entry-dir> <run-dir> <mark-t> <uid>…: vanilla poses from wolfsense rows).
Next: re-pin r27/r29 once fix-montage + restore-pose land.
Done 2026-12-05 on 173578452 (out/livestock/wolfpin.sh; r29's marks are start-4/end-4):
- r27: 28967 matches to 10.5 s (was 7 s). 28966 matches to 5.6 s, then ours runs 0.6 s early (Attack 7.1 vs 7.7).
  Bear 28849 matches to 4.1 s, then its Chase/Attack cycle runs 1.5 s early (Attack 6.1 vs 7.6) and it never takes
  vanilla's Flee at 12.8.
- r29: 28969/28970 acquire 28855 on time (Approach 12.6/17.9 vs 12.7/18.0; was 8 s late). After a ~30 s Approach,
  ours' Bark/Charge come 0.7 s late (28969 Charge 47.1 vs 46.4).
- Next is CircleDynamic poses on r29.
r27 drifts CLOSED (out/livestock/wolfpin/r27grid2; bear 28849 to its 12.8 Flee, 28966 to 13.2, 28967 24/26):
- Vanilla's bite clip is always ~1.0 s (100 bites in the recapture, Play→StopServer 0.945–1.023 s). An Attack
  outlives it because FSMComponent.Tick runs every RefreshInterval (0.5 s without a player near and a non-player
  target): the end transition waits for the next tick (r14 bear 26021: clip stop 2.299, exit 2.568).
- Ours' 0.05 s early FSM phase was the frame grid: zz-ws-r27/r29 now `frame_grid = true`.
- Wolf2FSM.Hurt's `Random.value > 0.5` (NPC attacker) was drawn from ours' sim stream; vanilla's is the draw right
  after SenseComponent.Hurt's recorded one: rand::value_after_recorded (8c3ae5abb).
Recapture (docs/corpus/CORPUS.md § Animal recapture): ai15-* pinned live on the grid, data/probes-animals.toml.
Restore NaN (fix-restorenan): the replay's first step lands on the save instant with SimTime delta 0, so
idle_speed's `moved / dt` was 0/0 for a restored agent with nonzero speed. idle_speed now returns at dt 0 (speed
kept, as vanilla's never-run frame would). Skipping the whole agent tick there instead broke ai6-roam (wolf 28807
speed 14.6 on its first tick). The zero-dt step itself is queued with fix-clocks.
Unchecked: ai15-hunt 26024 restores speed 0.0084 and reads 0 by t 0.09, maybe idle_speed's < 0.005 snap; not compared to vanilla.

CircleDynamic pose compare (<scratchpad>/gen2fsm/circlepose.py <capture> <run>): not yet possible.
- r10/r11: captures predate gen2_state prefab/mark_pos rows, so pre_window has no source; wolves absent in ours.
- r27 28967: ours already ~150 m off by its first Circle row (diverged at 7 s, Charge).
- r29 28969/28970: 12-19 m median, inherited from the 8 s late acquisition; redo after fix-montage.

Next:
1. After fix-montage + the restore pose fix: re-pin r29/r27 (scratch, --live), aicmp wolves; then CircleDynamic poses
   (r29 28969/28970: 117 rows; r10/r11).
2. Wolf target acquisition on the -mt entries: ai8-roam2-mt 31752 at 0.7 s and 31754 at 14.5 s, ai8-hunt-mt
   31754 at 9.3 s; check the targets for the same pre-window timing first.
3. fix-subs' rows, triaged 2026-12-04 on bf3a94d25: 26111 dies at vanilla's 19.69 s (only GroupChange 1/5 left);
   26204 no longer flagged. Parked: ai12-hunt 28866/28891 (restored Idle timing → re-run after fix-montage);
   ai8-herd 26222 (unsaved pre-window boar; ours' walk() ends on its Roam target → Idle, vanilla stands 10.6 m
   short at (-61.33, 22.0, 299.0) in Roam all window; needs restore-pose + a recapture with mark_pos).
4. rsf-ai predator/mod.rs:6: the tiger graph's gen2.json state `_Name`s.
5. Basic animals' Roam heal: ported on fix-gen2fsm8 f4cf0f047 (`Host.heal`, landed in tick.rs `land`); full A/B
   vs 638b2da3d 0/251 changed (no live basic animal roams hurt > 120 s after a hit). ai6-roam rabbit 12669
   (vanilla heals 10 → 100) is a pinned puppet critter (brain/mod.rs `live_class`): needs puppet Steps with the
   snapshot's baseCombat.health, or live critters. 6. ai6-roam recapture.
