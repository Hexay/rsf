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
- fix-npc4: the ports above wired into `Live` (`zones.rs`, `points.rs`, `throw.rs`, `arms.rs`);
  Human think queue on spliced frames; spawn-group NPCs' brains attach the frame they spawn;
  HumanNPC.Hurt → memory; lastAttacker / lastDealtDamage* / LastAttackedDir; scenario `Hurt`,
  `_health`, `EndSleeping`; the world check runs the start invokes + spawn-group tick.
  Events API (Bradley/NPCSpawner): `npc/brain/overrides.rs` — virtual info zone posed from a
  parent entity, spawn override for MovementTickStartDelay (events glue: `events_api.rs`, theirs).

## World check numbers (npcw1, 11 dumps, 387 vanilla NPC-dumps)

Before fix-npc4: 66 paired (state 44, pos<1m 18, health 61, target 34). Now 383 paired (the
4 vanilla-only rows are a ScarecrowNPC spawned late, dump 7+): state 290, container 290,
position < 1 m 171, health 383, has-target 309. fix-npc5 (senses LOS = the owner's
`CanSeeTarget`; dump target 0 for destroyed entities, as the tap's Unity-null): state 285,
pos 173, target 331 — tunnel dwellers closer, scarecrows' dump 3 worse.
Open divergences at dump 1 (f120):
ScientistNPC#1 Combat on `pl` vanilla Idle. Not sight: in capture npc8 (vanilla, probes)
`AiCaresAbout(s1 → pl)` returns true and s1 reacts, while npcw1's s1 only reaches state 18 by
f600. Census shows no unmatched draws f90–400, so check think order next: the det run's
`AIThinkManager` 2 ms budget (`realtimeSinceStartup`, `lastIndex` carried across frames) may
spread thinks over frames — ours thinks every queued brain each spliced frame.
Dead targets: vanilla's slot-0 target is gone by f600, ours by f1500 (pl's removal or senses
`Forget` timing). ScarecrowNPC#3 Chase vs vanilla Attack, several TunnelDwellers Roam/Combat vs Idle. Census:
vanilla's TickMovement first runs at f64 for scarecrows and scientists then jitters; ours' phase
differs. Junkpile FollowPath: npcs.json `paths` is empty for every zone, so it stays Error on
both sides (vanilla state 20) — not a divergence.

## Install at merge

Nothing new for out/truth (npcs.json was installed from the staged small file by the
coordinator). Keep `out/truth-stage/npc3/bigmap/npcs.json` for monument zones once the loader
takes a second path. The rebuilt truth extractor (defaultDesign) goes out with the next `task truth`.

## Vanilla bugs kept (port as-is)

- `AIBrainSenses.GetNearest`: `num` never updated → last live entity in range, not nearest.
- `AIInformationZone.GetBestMovePointNear(returnRandom)`: index over the 2048-slot buffer.
- `NPCDoorTriggerBox.OnTriggerEnter`: `layer & 17` (a value, not a mask bit).

## Next, in order

1. World check: the open divergences above (diff ours' and vanilla's det-rand per frame around
   f64–f120). Zone grid needs the zone's `CellSize` in NpcDump; `RoamAroundHomePoint` too.
2. Brain-host gaps, TODOs in code (NPCS.md § Live brains): ducking, gestures, safe zones,
   healing, scarecrow melee strike, think budget.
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
