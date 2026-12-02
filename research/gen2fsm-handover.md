# fix-gen2fsm handover (push 37, 2026-12-02)

Results and causes: research/ai/gen2fsm.md § Push 37 (and § Push 36, 35).

- Vanilla wolf-sense dumps: out/botfarm/gen2fsm/r1-r3 (probe.jsonl from data/probes-wolfsense.toml; r3 has
  `mark_target`). Read with `replay probes <r>/probe.jsonl --ent <wolf> --fn TickTargeting`. To re-pin:
  `replay regress pin out/botfarm/gen2fsm/r<n> <scratch name> --live` (removed again after use).
- Vanilla: stopped (repro down) and the clone removed. A new dump needs a fresh reflink clone of
  rust-builds/26139947, then `BOTFARM_REPRO_RUN=gen2fsm tools/locked.sh vanilla task repro:up -- --server-dir
  <clone> --port 29440 --probes data/probes-wolfsense.toml`.
- Run dirs: out/gen2fsm/ab8 (push 36's A/B), wolfsense{,2}-aicmp.txt (r1/r2 aicmp).
- Staged truth: out/truth-stage/gen2fsm/hd/gen2.json (+ `headDispensers`); install:
  out/gen2fsm/install-gen2-headdispensers.sh (not run; nothing at runtime reads gen2.json's new key).
- Profiling: tools/samply-top.py. Scratch: <scratchpad>/gen2fsm/aicmp-ab.sh, states.py.
- Live trial without editing tomls: an entry's `server = […]` wins over `RSF_REGRESS_SERVER`, so delete the
  opt-out lines in the worktree, run, and `git checkout` them back.

Next:
1. Wolf target switches (opt-outs stay): ai8-hunt 26288 Bark 3.5 s early, ai8-roam2 26290/26291 Charge the
   bot 7.5 s late, ai5-roam-warm, ai10-critters 29033. Recapturing these entries with `mark_target` is the
   cheap first try (r2's 1 s role swap was the missing target). Then compare CircleDynamic poses (r1 28760,
   0.8 s late Charge at the 12 m range) with more pose rows, and the focus-aggressor path (SenseComponent:743).
2. fix-subs' rows: ai12-hunt bear 28866 / boar 28891, ai9-bears 26111, ai8-herd boar 26222 (pinned
   bears/boars that vanilla kills or stops). ai8-hunt 26204 is fixed on master (fix-noclip AntiHackVelocity).
3. rsf-ai predator/mod.rs:6: wire the tiger graph's gen2.json state `_Name`s ("approach", "Combo circle",
   "fast sneak", …; ours' defaults differ). Changes its state names and body keys. Jellyfish/turtle already match.
4. Basic animals' Roam heal (env.rs `roam_reset` has no world).
5. ai6-roam needs a recapture with HerdTap `other` to restore its mid-fight wolves.

Files read this push (path:range → fact):
- Rust.Ai.Gen2/SenseComponent.cs:339 entitiesWeAreAwareOf, :343 Target, :398 lastTargetTime, :743 focus-aggressor
  TrySetTarget in Hurt, :1395 TrySetTarget(newTarget, bypassCooldown), :1436 TickTargeting.
- Wolf2FSM.cs:208-232: Approach → Charge on Trans_TargetInRange 12 (Bark branch when no ally barked); Charge →
  Attack at 2 m with a straight path.
- State_CircleDynamic.cs:11-47 fields (clockWise, burstSpeedIndexOffset, randomAngle), :91 OnStateUpdate.
- tools/tap/src/HerdTap.cs:145 WithSense (mark rewrite), :98 SenseTarget; ProbeSense.cs encodes entity-keyed dicts.
