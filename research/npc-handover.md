# NPC AI port handover (branch fix-npc1, worktree /srv/agents/work/rf-npc1)

Task: port the Gen1 player-NPC decision layer (HumanNPC / ScarecrowNPC `BaseAIBrain`) exactly.
State and oracle: docs/server/AI.md § Gen1 NPC brains. Recon: research/ai/human-brain-map.md,
research/ai/human-nav-weapons.md (read these first; both have file:line refs into out/decomp).

## Done (fix-npc1)

- `crates/rsf-npc`: designs (cfg/ai protobuf), all 27 events, AIEvents.Tick, memory, Think /
  SwitchToState / blinding, ScientistBrain's states and the base FollowPath / MoveTowards /
  NavigateHome / Mounted bodies, over `Host` + `Nav` traits.
- Oracle: `HumanNPC.ServerThink` vectors (see AI.md), all passing on the captures below. Tooling
  changes: rsf-vectors `Call.rng` (callee post Random) and `Snap.rrt`; tap `OwnerOf` for Gen1 AI
  parts, `ProbeValue` for AIPoint/AIMovePoint/AIInformationZone/AIMovePointPath, `rrt` clock.
- Captures: out/vectors/npc (first, no awake target) and out/vectors/npc2 (awake bare players).

## Next, in order

1. **Coverage.** Combat/Chase/Cover need a target GetBestTarget accepts; check npc2's state mix
   (python over `HumanNPC.ServerThink.jsonl`, pre/post `Brain.CurrentState.StateType`). If still
   none: the bare player.prefab may fail `AiCaresAbout` (transfer protection? not on navmesh?) —
   probe `AIBrainSenses.AiCaresAbout` ret. A zone is needed for Chase/TakeCover moves: spawn at a
   monument with AI zones (bigmap) or rely on the save's tunnel dwellers (they have zones).
2. **ScarecrowBrain** (Idle/Chase/Attack/Roam/BaseFleeState; `ScarecrowNPC.ServerThink` override,
   0.1 s InvokeRepeating + think manager): probe `ScarecrowNPC.ServerThink` `like` the HumanNPC one.
3. **Senses** (`AIBrainSenses.Update`, SimpleAIMemory, GetBestTarget/GetNearest* — the "last in
   range" bug) as its own vector port; then the callee answers shrink.
4. **Truth dump**: per NPC prefab brain/navigator fields + Designs filenames; per monument zone the
   points/cover/paths (map §5 lists the fields). Without it the server cannot host brains.
5. Navigator over rsf-ai's agent port (`updatePosition` off, 0.1 s TickMovement copies the agent
   pose), weapons (TickAttack/ShotTest bursts; replays already pin shots), NPCDoorTriggerBox.
6. Server host (`+rsf.ai`-style flag, puppets stay default) and a world check.

## Gotchas

- First think: `lastThinkTime` 0 → delta = Time.time (every event fires at once).
- Default state is entered inside `base.InitializeAI`, before ScientistBrain sets `PathFinder`
  (`Core::path_finder` false → Roam/Chase/Dismounted error).
- Wall-clock reads (memory stamps, TimeSinceThreat, think budget, nav delta) are unseedable;
  replays must pin them.
- `AIPoint.SetUsedBy(user)` (one arg) is a different overload from `(user, 5f)`: no ClearUsed.
- FollowPath's `GetNextPointIndex(ref direction)`: the oracle does not see the new direction yet.
- Vanilla clone: /srv/agents/work/rust-builds/26139947-npc1 (deleted at hand-back; recreate with
  `cp -a --reflink=always`), port 29620, `TAP_BIN=out/tap-bin/npc1`.
