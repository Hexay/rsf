# NPC AI port handover (branch fix-npc2, worktree /srv/agents/work/rf-npc2)

Task: port the Gen1 player-NPC decision layer (HumanNPC / ScarecrowNPC `BaseAIBrain`) exactly.
State and oracle: docs/server/AI.md § Gen1 NPC brains. Recon: research/ai/human-brain-map.md,
research/ai/human-nav-weapons.md (file:line refs into out/decomp).

## Done

- fix-npc1: designs, all 27 events, AIEvents.Tick, memory banks, Think/SwitchToState/blinding,
  ScientistBrain states, base FollowPath/MoveTowards/NavigateHome/Mounted; ServerThink oracle.
- fix-npc2:
  - Coverage: bare players were never in SenseRange/vision of the npc.txt scientists (spawned
    18 m off); `data/scenarios/npc-combat.txt` puts awake players next to the surface scientists,
    the save's tunnel dwellers (they have zones: Chase move points, TakeCover/Cover) and two
    scarecrows. Checked in: `HumanNPC.ServerThink` 404/404 (Idle, Roam, FollowPath, Combat,
    Chase, TakeCover, Cover, all switches between them).
  - ScarecrowBrain (`scarecrow.rs`: Idle, Chase with beancans, Attack, Roam, + `BaseFleeState` in
    `base_states.rs`); `FleeNav` trait for its leaves. `ScarecrowNPC.ServerThink` 20/20 checked in
    (Idle/Roam/Chase; the capture had no Attack/Flee entry).
  - Senses ported (`senses.rs` Update/UpdateSenses/AiCaresAbout/IsValidSenseType/IsTargetInVision/
    UpdateKnownPlayersLOS, `sense_memory.rs` SimpleAIMemory, `sense_query.rs` GetNearest with the
    "last in range" bug kept, `HumanNPC.GetBestTarget`) and a vector port for each
    (`vector/senses.rs`). GetBestTarget: 2 checked in (238/472 pass on npc4); Senses NOT yet
    passing (below).
  - rsf-vectors: `Observed::this_node` compares an id-less `this` (component) node.
  - Truth: `tools/truth/src/NpcDump.cs` → `npcs.json` (per-prefab brain/navigator/agent fields +
    design filenames; per loaded AIInformationZone: box, flags, cover/move points, paths).
    Written and registered, NOT run yet.

## Vanilla bugs kept (port as-is)

- `AIBrainSenses.GetNearest`: `num` never updated → last live entity in range, not nearest.
- `AIInformationZone.GetBestMovePointNear(returnRandom)`: index over the 2048-slot buffer.

## Next, in order

1. Senses oracle (capture out/vectors/npc4, `RSF_NPC_VECTORS=out/vectors/npc4/vec RSF_NPC_ALL=1`):
   - `MemoryDuration`, `maxRange`, `IsNpc` show as "vanilla wrote … not modelled": state keys
     that differ pre/post only because the senses node is re-walked; report them from `Params`.
   - `Memory.All.*.Entity` vanilla `[…, null]`: destroyed entities stay in `All` as null; keep
     dead refs (ids) in the port and encode them as null when the node is gone.
   - `Memory.LOS.*` order (HashSet enumeration) — compare as a set.
   - `LastThreatTimestamp` = realtime stamp (rrt) — check which vectors lack `rrt`.
   - AiCaresAbout: 172 skip on `CanLastNoiseBeHeard` (listenRange > 0 on dwellers): probe it.
   - GetBestTarget 234 fails are `call 0`: the `IsLOS` order vs `get_Health`/probe nesting; look.
2. ServerThink: 15 human + 36 scarecrow npc4 vectors fail only because the new `BasePlayer.InSafeZone`
   probe now shows TargetLost's (and Attack's) safe-zone check: make `in_safe_zone` a leaf in
   `event.rs` TargetLost / `scarecrow.rs` attack_think. Then re-pick npc4 (`pick.py` logic:
   per (design, pre, post, callee names) bucket).
3. Run the truth dump (`RSF_TRUTH_ONLY=npcs tools/truth-run.sh`, small map with SAVE= the m2 save
   and bigmap SEED=2026 SIZE=2000 for monument zones) and a loader in rsf-server `truth::`.
4. Navigator over rsf-ai's agent port, weapons (TickAttack/ShotTest), NPCDoorTriggerBox.
5. Server host behind a live-brain flag (puppets stay default) and a world check.

## Gotchas

- First think: `lastThinkTime` 0 → delta = Time.time (every event fires at once).
- Default state is entered inside `base.InitializeAI`, before `PathFinder` is set.
- Wall-clock reads (memory stamps, TimeSinceThreat, think budget, nav delta) are unseedable.
- `AttackTick`'s shot hits within the think: shooter/victim damage fields are `UNMODELLED`.
- Scarecrow beancan statics (`NextBeanCanAllowedTime`, convars) are answered by whether vanilla
  went on to `TryUseThrownWeapon`; GetBestFleePosition's `out` by the following SetDestination.
- `vectors --cap/--per-shape` defaults keep few rare-state thinks: re-run the `vectors` bin on
  probe.jsonl with `--cap 3000 --per-shape 40`.
- Vanilla clone deleted; recreate `cp -a --reflink=always rust-builds/26139947 …-npcN`, port
  29620, `TAP_BIN=out/tap-bin/npc1` (tap unchanged), capture:
  `SYSTEM=npc-combat PROBES=data/vector-probes/npc.toml OUT=out/vectors/npcN FRAMES=4800
  RSF_PROBE_MAX_MB=3000 tools/locked.sh vanilla sh tools/vectors-run.sh` (~7 min).
