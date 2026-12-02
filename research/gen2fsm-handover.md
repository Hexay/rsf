# fix-gen2fsm handover (push 35, 2026-12-01)

Results and causes: research/ai/gen2fsm.md § Push 35.

- Run dirs (devbox2): out/gen2fsm/ab4 (final full A/B), ab4-control (A/A on its 8 DIFFs),
  aicmp4 (aicmp A/B per changed entry), ab1/aicmp1 (first A/B: wolves live everywhere, no restore fix).
- Binaries: out/gen2fsm/bin-f18db5260/replay (branch), base out/bin/c5fbeddb0….
- Staged truth: out/truth-stage/gen2fsm/hd/gen2.json (+ `headDispensers`); install:
  out/gen2fsm/install-gen2-headdispensers.sh (not run; nothing at runtime reads gen2.json's new key).
- Clone left: /srv/agents/work/rust-builds/26139947-gen2fsm (no server running), kept for the recapture.
- Scratch tools: <scratchpad>/gen2fsm/aicmp-ab.sh (aicmp of an ab-bytes dir's a/b runs, changed
  animals), samply_top.py (inclusive/self % per fn from a `samply record --unstable-presymbolicate` profile).

Next:
1. Wolf target acquisition timing: ai8-hunt 26289-26291 enter Approach 8 s late. Start with aicmp
   (out/gen2fsm/aicmp4/ai8-hunt.b.txt), then the TickTargeting/vision dump the 26128 section lists.
   Done when the 4 opted-out entries can drop `+rsf.wolf.live 0`.
2. Basic animals' Roam heal (env.rs `roam_reset` has no world).
3. ai6-roam needs a recapture with HerdTap `other` to restore its mid-fight wolves.

Files read this push (path:range → fact):
- Rust.Ai.Gen2/State_Roam.cs:145-152: Reset = ClearTarget, Blackboard.Clear, heal (healthFraction<1, SecondsSinceAttacked>120).
- State_EatFood.cs (all): corpse Hurt(2.5) then IsDead; DroppedItem amount*0.5 floor, DestroyItem+Kill, else MarkDirty.
- Trans_InitialAlliesNotFighting.cs: ally `GetComponent<SenseComponent>().FindTarget(out _)` (clears untargetable).
- SenseComponent.cs:1223 (TickFoodDetection HeadDispenser/InSameTeam), :1034 InSameTeam, :1358 FindTarget, :1423 ClearTarget.
- WorldItem.cs:174 DoItemNetworking, :352 DestroyItem, :366 OnItemDirty; BaseCombatEntity.cs:873 SetHealth.
