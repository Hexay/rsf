# NPC AI port handover (branch fix-npc3, worktree /srv/agents/work/rf-npc3)

Task: port the Gen1 player-NPC decision layer (HumanNPC / ScarecrowNPC `BaseAIBrain`) exactly and
run it live. State, oracle, vector counts and harness gotchas: docs/server/AI.md § Gen1 NPC brains;
the server host: docs/server/NPCS.md § Live brains. Recon: research/ai/human-brain-map.md,
research/ai/human-nav-weapons.md (file:line refs into out/decomp).

## Done

- fix-npc1/2: designs, events, memory, Think/SwitchToState, ScientistBrain + ScarecrowBrain
  states, senses, ServerThink oracle, NpcDump.
- fix-npc3 (merged to master at 2115fd05): senses vectors, navigator NavMesh branch, fire
  timeline, prefab config from truth npcs.json, NPC door trigger.
- fix-npc3 after that merge:
  - `crates/rsf-server/src/npc/brain/`: live brains behind `+rsf.npc.live 1` (puppets stay
    default), npcs.json + designs + zones loader, every engine trait over the ECS, live
    `BaseProjectile.ServerUse`, `rsf.dumpnpc`.
  - World check `task npc:world` (tests/npc_world.rs) vs vanilla det run `out/vectors/npcw1`
    (tap `ScenarioNpcs.cs`, tap bin out/tap-bin/npc3). See § World check numbers.
  - Ports, vector-checked on capture npc8 (6289 pass / 0 fail / 90 skip; checked-in 893 pass):
    `zone.rs` GetBestMovePointNear / GetBestCoverPoint (+ `zone_grid.rs`, untested: no zone in
    npc8 has an AIInformationGrid), `roam_point.rs` GetBestRoamPoint, `path_finder.rs`
    GetRandomPositionAround / GetBestRoamPosition(FromAnchor) / GetBestFleePosition,
    `thrown.rs` TryUseThrownWeapon, `reload.rs` AttemptReload. Engine traits: `draws::Draws`,
    `zone::ZoneHost`, `path_finder::PathHost`, `thrown::ThrowHost`, `reload::ReloadHost`.
  - Not ported: SetDestination's base-nav / A* branches — no vector reaches them (all 313
    SetDestination vectors have CanUseNavMesh; needs pets or cargo scientists in a scenario).

## World check numbers (npcw1, 11 dumps, 387 vanilla NPC-dumps)

Only the scenario's 6 NPCs (3 scientists, 3 scarecrows) exist on ours: the save's spawn-group
NPCs (8 tunnel dwellers, 4 underwater dwellers, 7 scarecrows) are vanilla-only (321 rows) — the
harness does not spawn them; find why first. Of the 66 paired rows: state 44, container 44,
position < 1 m 18, health 61, has-target 34. The census flags ours' scarecrows'
`BaseAIBrain.TickMovement` invoke draws at f64 as ones vanilla does not make (its start delay or
phase differs for ScarecrowNPC). First divergences: ScientistNPC#1 enters Combat at
f120 (vanilla still Idle; think timing / AIThinkManager visit or first-think delta), the
junkpile scientist's FollowPath (paths not loaded), scarecrows Idle→Chase timing.

## Install at merge

Nothing new for out/truth (npcs.json was installed from the staged small file by the
coordinator). Keep `out/truth-stage/npc3/bigmap/npcs.json` for monument zones once the loader
takes a second path. The rebuilt truth extractor (defaultDesign) goes out with the next `task truth`.

## Vanilla bugs kept (port as-is)

- `AIBrainSenses.GetNearest`: `num` never updated → last live entity in range, not nearest.
- `AIInformationZone.GetBestMovePointNear(returnRandom)`: index over the 2048-slot buffer.
- `NPCDoorTriggerBox.OnTriggerEnter`: `layer & 17` (a value, not a mask bit).

## Next, in order

1. Server: route `npc/brain/points.rs` through the zone / roam-point / path-finder ports
   (implement `ZoneHost`, `PathHost` on `Live`: terrain/biome/topology predicates exist for
   animals in `animal/brain/env.rs`; one persistent `rsf_npc::zone::Zone` per zone, its grid
   needs the zone's `CellSize` in NpcDump), `thrown` (`ThrowHost`; the throw itself =
   `npc::throws` downstream) and `reload` (`ReloadHost`, replacing arms.rs' stand-in).
2. World check: spawn the save's spawn-group NPCs in the harness; then the first divergences
   above. Brain-host gaps are TODOs in code (NPCS.md § Live brains).
3. NPCDoorTriggerBox vectors (probe OnTriggerEnter / TryOpenDoorFor in a tunnel-door scenario).
4. A scenario with a cargo scientist / pet for SetDestination's A* / base-nav branches.

## Gotchas

- First think: `lastThinkTime` 0 → delta = Time.time (every event fires at once).
- Default state is entered inside `base.InitializeAI`, before `PathFinder` is set.
- Wall-clock reads (memory stamps, TimeSinceThreat, think budget, nav delta) are unseedable.
- Probe toml edits only reach a capture booted after them.
- `RSF_NPC_VECTORS` must be absolute (the test runs from the crate dir).
- Most prefabs have empty `designs`: the brain's `DefaultDesignSO` (`defaultDesign`) is the design.
- Out params (SamplePosition's hit) are not recorded: the harness reads them off the next call.
- Invokes only run under lockstep's InvokeHandler: the brain's TickMovement falls back to a
  frame-driven 0.1 s clock without one (`Body::next_move`).
- Capture (~6 min, delete probe.jsonl after): clone
  `cp -a --reflink=always rust-builds/26139947 rust-builds/26139947-npcN`, then
  `SYSTEM=npc-combat PROBES=data/vector-probes/npc.toml OUT=out/vectors/npcN FRAMES=4800
  RSF_PROBE_MAX_MB=5000 SERVER_DIR=… PORT=29620 TAP_BIN=out/tap-bin/npc3 VEC_OUT=out/vectors/npcN/vec
  CAP=3000 PER_SHAPE=40 tools/locked.sh vanilla sh tools/vectors-run.sh`.
- World-check capture: NPCS.md § Live brains.
- Truth: `SERVER_DIR=<clone> RSF_TRUTH_ONLY=npcs DEST=out/truth-stage/… TRUTH_BIN=out/truth-bin-x
  tools/locked.sh vanilla sh tools/truth-run.sh` (+ `SAVE=… SEED=12345 SIZE=1000` or `SEED=2026 SIZE=2000`).
