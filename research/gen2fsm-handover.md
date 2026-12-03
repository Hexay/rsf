# fix-gen2fsm handover (push 38, 2026-12-03)

Results and causes: research/ai/gen2fsm.md § Push 38 (and § Push 37, 36).

- Captures: out/botfarm/gen2fsm/r1-r20. r1-r3, r9-r11 wolfsense probes; r5-r8 the -mt sources; r12-r20
  data/probes-herdkick.toml (r16-r20 carry `herd_blow`; r19 = ai13-herdkick, r17 = ai13-herdkick-bull).
- Staged: out/regress-stage/{ai5-roam-warm,ai8-roam2,ai8-hunt,ai10-critters}-mt (fix-gen2fsm4; main installs).
  ai13-herdkick{,-bull} are pinned straight into out/regress.
- Vanilla: stopped; clone rust-builds/26139947-gen2fsm kept for recaptures (remove when done). Re-up:
  `BOTFARM_REPRO_RUN=gen2fsm tools/locked.sh vanilla task repro:up -- --server-dir <clone> --port 29440 --probes <file>`.
- Tap det A/B: <scratchpad>/gen2fsm/det-ab.sh (base worktree rf-gen2fsm-base at origin/master; remove when done).
- Per-blow check: ours logs `herd blow <owner> → <target>: hit|miss` (server.log DEBUG); vanilla's from
  probe.jsonl SenseComponent.Hurt rows ±0.05 s of each `herd_blow`.

Next:
1. Pre-window unseen animals (r19/r20 bear 27202, r10 wolves 29114/29115): no replay source; fix-livestock's
   gen2_state mark rows (prefab/health/age) are the input; then the CircleDynamic pose compare on r10/r11.
2. Wolf target switches (opt-outs stay): ai8-hunt 26288, ai8-roam2 26290/26291, ai5-roam-warm, ai10-critters;
   compare against the -mt entries once installed.
3. fix-subs' rows: ai12-hunt bear 28866 / boar 28891, ai9-bears 26111, ai8-herd boar 26222.
4. rsf-ai predator/mod.rs:6: the tiger graph's gen2.json state `_Name`s.
5. Basic animals' Roam heal (env.rs `roam_reset` has no world). 6. ai6-roam recapture.

Files read this push (path:range → fact):
- Rust.Ai.Gen2/State_Attack.cs:29-68: OnStateEnter invokes DoDamage at Delay + AI.defaultInterpolationDelay;
  OnStateExit cancels it; DoDamage = FindTarget → OnAttacked(Damage, DamageType, Owner).
- LivestockAnimalFSM.cs:2860-2890 State_ShovingAttack.DoDamage (MagnitudeXZ ≤ hitRange, hitAngle 180 = no facing).
- State_AttackWithTracking.cs:51-58 DoDamage (visibility < 1 s, Distance < radius, player strafe dodge).
- SenseComponent.cs:1358 FindTarget (CanTarget else ClearTarget); FSMStateBase.cs:10 Owner, :46 Senses.
