# fix-gen2fsm handover (push 36, 2026-12-02)

Results and causes: research/ai/gen2fsm.md § Push 36 (and § Push 35).

- Run dirs (devbox2): out/gen2fsm/ab8 (final full A/B vs a46e44939), ab6/ab7 (the two rejected
  bite rules), ai8-hunt-live{,2,3}.txt / {ai5-roam-warm,ai8-roam2,ai10-critters}-live.txt (aicmp, wolves live).
- Binaries: out/gen2fsm/bin-wip3/replay (= b033626b4), base out/bin/a46e44939…/replay.
- Staged truth: out/truth-stage/gen2fsm/hd/gen2.json (+ `headDispensers`); install:
  out/gen2fsm/install-gen2-headdispensers.sh (not run; nothing at runtime reads gen2.json's new key).
- Clone left: /srv/agents/work/rust-builds/26139947-gen2fsm (no server running), for the SenseComponent
  dump; remove it when that is done.
- Profiling: tools/samply-top.py. Scratch: <scratchpad>/gen2fsm/aicmp-ab.sh, states.py (both sides' state
  entries for some uids; the time axes are not aligned).
- Live trial without editing tomls: an entry's `server = […]` wins over `RSF_REGRESS_SERVER`, so delete the
  opt-out lines in the worktree, run, and `git checkout` them back.

Next:
1. Wolf target switches (opt-outs stay): ai8-hunt 26288 Bark 3.5 s early, ai8-roam2 26290/26291's switch
   12639 → bot 7.5 s late, ai5-roam-warm, ai10-critters 29033. Needs vanilla's SenseComponent rows
   (§ 26128 rows) from a repro on the clone; ours has no sight trace yet.
2. fix-subs' rows: ai12-hunt bear 28866 / boar 28891, ai9-bears 26111, ai8-hunt 26204, ai8-herd boar 26222
   (pinned bears/boars that vanilla kills or stops; ai8-hunt's is an AntiHack too-far reject on the bear).
3. Basic animals' Roam heal (env.rs `roam_reset` has no world).
4. ai6-roam needs a recapture with HerdTap `other` to restore its mid-fight wolves.

Files read this push (path:range → fact):
- Rust.Ai.Gen2/SenseComponent.cs:1006-1031 UpdateEntityVisibility (LOS only for non-NPC players), :1306 CanTarget, :1358 FindTarget, :1436 TickTargeting.
- State_Attack.cs (all): Invoke(DoDamage, Delay+AI.defaultInterpolationDelay); DoDamage = FindTarget → OnAttacked(Damage, Bite, Owner, ignoreShield false). No montage RPC.
- BaseCombatEntity.cs:1228 OnAttacked(float…) → HitInfo; BasePlayer.cs:17219-17274 OnAttacked sends TakeDamageHit when info.hasDamage.
- ConVar/AI.cs:269 defaultInterpolationDelay = 0.1.
- tools/replay/src/animals.rs:~285 immortal bites (now `immortal_biter`); animal/puppet.rs:135 rsf.ai.live drops a live brain's pins and bites.
