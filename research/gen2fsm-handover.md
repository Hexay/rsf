# fix-gen2fsm handover (push 39, 2026-12-03)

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

Next:
1. Kick compare on r21/r24 (most herd_blow) vs vanilla's Hurt rows; CircleDynamic pose compare on r10/r11.
2. Wolf target switches (opt-outs stay): ai8-hunt 26288, ai8-roam2 26290/26291, ai5-roam-warm, ai10-critters;
   compare against the -mt entries.
3. fix-subs' rows: ai12-hunt bear 28866 / boar 28891, ai9-bears 26111, ai8-herd boar 26222.
4. rsf-ai predator/mod.rs:6: the tiger graph's gen2.json state `_Name`s.
5. Basic animals' Roam heal (env.rs `roam_reset` has no world). 6. ai6-roam recapture.
