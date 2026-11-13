# NPC AI port handover (branch fix-npc3, worktree /srv/agents/work/rf-npc3)

Task: port the Gen1 player-NPC decision layer (HumanNPC / ScarecrowNPC `BaseAIBrain`) exactly.
State, oracle, vector counts and harness gotchas: docs/server/AI.md § Gen1 NPC brains. Recon:
research/ai/human-brain-map.md, research/ai/human-nav-weapons.md (file:line refs into out/decomp).

## Done

- fix-npc1: designs, all 27 events, AIEvents.Tick, memory banks, Think/SwitchToState/blinding,
  ScientistBrain states, base FollowPath/MoveTowards/NavigateHome/Mounted; ServerThink oracle.
- fix-npc2: npc-combat scenario, ScarecrowBrain + BaseFlee, senses port, NpcDump written.
- fix-npc3:
  - Senses vectors all pass (config echo, null refs kept, LOS as a set, det-clock stamps,
    `CanLastNoiseBeHeard` ported, an answered AiCaresAbout keeps its SetLOS); InSafeZone is a
    `Host` leaf; scarecrow Attack/Flee covered (scarecrow `sa` + p8 in npc-combat.txt).
  - `navigator.rs` (`BaseNavigator` destination layer, NavMesh branch) over `agent_host::AgentHost`.
  - `weapons.rs` (TickAttack, ShotTest, TriggerDown, CancelBurst) over `Arms`.
  - `prefab.rs`: truth `npcs.json` → senses params, nav params, navigator config, designs.
  - `rsf_deploy::doors::npc_trigger` (NPCDoorTriggerBox; vanilla's `layer & 17` test kept).
  - Truth run into staging: `out/truth-stage/npc3/small` (m2 save: 37 prefabs, 11 zones),
    `out/truth-stage/npc3/bigmap` (SEED=2026 SIZE=2000: 180 zones).

## Install at merge

`out/truth-stage/npc3/small/npcs.json` → `out/truth/26139947/npcs.json`; keep the bigmap one
beside it for monument zones (e.g. `out/truth/26139947/bigmap/npcs.json`) once a loader picks a
path. Rebuild `out/truth-bin/26139947` from this branch's `tools/truth` (NpcDump `defaultDesign`).

## Vanilla bugs kept (port as-is)

- `AIBrainSenses.GetNearest`: `num` never updated → last live entity in range, not nearest.
- `AIInformationZone.GetBestMovePointNear(returnRandom)`: index over the 2048-slot buffer.
- `NPCDoorTriggerBox.OnTriggerEnter`: `layer & 17` (a value, not a mask bit).

## Next, in order

0. Once fix-events10 is on master: merge origin/master (TruthMod.cs conflict = keep both
   `o.Run("ch47", …)` and `o.Run("npcs", …)`), build, plain `tools/fixgate.sh` (all 165 regress
   entries run: Cargo.lock gains rsf-npc). Last gate: build/test/clippy ok, regress stopped at
   64/165 (all PASS) when preempted.
1. Server host behind a live-brain flag (puppets stay default in replays): implement `Host`,
   `Nav`, `FleeNav`, `SenseHost`, `AgentHost` (rsf-ai agent + rsf-nav), `Arms` over the ECS;
   `truth::` loader for npcs.json → `prefab::parse_all`. Then a world check (scenario compare).
2. Ports with vectors captured but unported: AIInformationZone GetBestRoamPoint /
   GetRandomPositionAround / GetBestMovePointNear / GetBestCoverPoint; TryUseThrownWeapon,
   AttemptReload; the base-nav / A* navigator branches (SetDestination's non-NavMesh paths).
3. NPCDoorTriggerBox vectors (probe OnTriggerEnter / TryOpenDoorFor in a tunnel-door scenario).

## Gotchas

- First think: `lastThinkTime` 0 → delta = Time.time (every event fires at once).
- Default state is entered inside `base.InitializeAI`, before `PathFinder` is set.
- Wall-clock reads (memory stamps, TimeSinceThreat, think budget, nav delta) are unseedable.
- Probe toml edits only reach a capture booted after them (npc5 ran the old probes).
- `RSF_NPC_VECTORS` must be absolute (the test runs from the crate dir).
- Most prefabs have empty `designs`: the brain's `DefaultDesignSO` (`defaultDesign`) is the design.
- Capture (~6 min, delete probe.jsonl after, ~600 MB): recreate the clone
  `cp -a --reflink=always rust-builds/26139947 rust-builds/26139947-npcN`, then
  `SYSTEM=npc-combat PROBES=data/vector-probes/npc.toml OUT=out/vectors/npcN FRAMES=4800
  RSF_PROBE_MAX_MB=5000 SERVER_DIR=… PORT=29620 TAP_BIN=out/tap-bin/npc1 VEC_OUT=out/vectors/npcN/vec
  CAP=3000 PER_SHAPE=40 tools/locked.sh vanilla sh tools/vectors-run.sh`.
- Truth: `SERVER_DIR=<clone> RSF_TRUTH_ONLY=npcs DEST=out/truth-stage/… TRUTH_BIN=out/truth-bin-x
  tools/locked.sh vanilla sh tools/truth-run.sh` (+ `SAVE=… SEED=12345 SIZE=1000` or `SEED=2026 SIZE=2000`).
