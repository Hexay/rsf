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
The -mt items' "ours not hit" (ai8-hunt-mt 31753) are likely this bug: re-check after push 40 lands.

CircleDynamic pose compare (<scratchpad>/gen2fsm/circlepose.py <capture> <run>): not yet possible.
- r10/r11: captures predate gen2_state prefab/mark_pos rows, so pre_window has no source; wolves absent in ours.
- r27 28967: ours already ~150 m off by its first Circle row (diverged at 7 s, Charge).
- r29 28969/28970: 12-19 m median, inherited from the 8 s late acquisition; redo after fix-montage.

Next:
1. After fix-montage + the restore pose fix: re-pin r29/r27 (scratch, --live), aicmp wolves; then CircleDynamic poses
   (r29 28969/28970: 117 rows; r10/r11).
2. Wolf target acquisition on the -mt entries: ai8-roam2-mt 31752 at 0.7 s and 31754 at 14.5 s, ai8-hunt-mt
   31754 at 9.3 s; check the targets for the same pre-window timing first.
3. fix-subs' rows: ai12-hunt bear 28866 / boar 28891, ai9-bears 26111, ai8-herd boar 26222.
4. rsf-ai predator/mod.rs:6: the tiger graph's gen2.json state `_Name`s.
5. Basic animals' Roam heal (env.rs `roam_reset` has no world). 6. ai6-roam recapture.
