# NPC / spawn parity handover

Worktree /srv/agents/work/rf-npc3 (out/ symlinked; tmp-npc*/ scripts live there). Goal: identical to
vanilla 26139947, world state included; real ports only. Facts: docs/server/AI.md § Gen1 NPC brains,
docs/server/NPCS.md, docs/net/replay/STREAMS.md § Spawn stream. Finished passes (fix-npc1 … fix-npc69,
fix-spawn10): `git log -p -- research/npc-handover.md research/npc-handover-1.md research/spawn-handover.md`.

## Exact pass

Playbook docs/server/EXACT-PASS.md; ai lane notes: research/ai-handover.md § Exact pass.
- fix-wire-ai (2026-11-21): rsf-npc math.rs delegates to oracle-checked ports (Mathf.Cos/Sin,
  Vector3.MoveTowards and `*` from rsf-unity; Distance2D = rsf-ai `magnitude_xz`, MathOracle rows).
- fix-ai-hosts a592c4fc0: ScientistNPC2's IsNavmeshReady guard runs rsf-ai `fsm::navready`
  (Humanoid `BoundAgent`, animal/brain/nav_ready.rs); no entry runs a sci2 brain.
- No regress entry reaches an rsf-npc port (`rsf_vectors::cover::hit` coverage, fix-exact-ai), so
  nothing here verifies from entries: it needs Gen1 NPC scenarios or vectors.
- Open TODO(exact): npc_rules SetAimDirection (virtual; HumanNPC override is the server's),
  move_host BaseNavigator link traversal, nav_move/npc_player `ToString()` log text.

## Start here

- Work comes from `task port:queue -- ai --ready` (callees first; also `-- spawn --ready`); ai, vehicles
  and electricity are the priority systems (tools/rsre/README.md § queue, names in data/systems.toml).
- Divergence hunting only for a merge-blocking regress entry. Each fix branch starts from origin/master
  (never the previous fix branch), bigger branches, landed in batched merge waves.
- Progress: `porttags progress --merges`.

## Tools

- Det A/B on the m2 save, scenario supply-timers (vanilla out/npc55/vsup2):
  `bash tmp-npc68/sup.sh <name> [pins]` from the rf-npc3 root. Ours = `tmp-npc53/ours-fresh.sh
  out/npc68/<name> 20 +rsf.pins out/npc68/pins-vsup2.json +rsf.save
  out/m2-26139947/proceduralmap.1000.12345.289.sav +rsf.lockstep 0.03125 +rsf.detfill out/npc55/vsup2
  +rsf.scenario out/npc55/supply-timers.txt`, then `target/sim/replay spawndiff out/npc55/vsup2
  out/npc68/<name>`. LOG adds `rsf_server::invoke=trace` ("invoke add" lines).
- Pins of a vanilla det boot: `replay bootpins <dir> <out> [sites]` (writes `"boot": true`; older pins
  files lack it: regenerate). out/npc68/pins-vsup2.json = npc55's file + the flag.
- Idle spawn stream on m2 (refs out/det/sp2 960 frames + invokes, out/det/sp3 2880 frames):
  `target/sim/rsf-server +rsf.map out/m2-26139947/proceduralmap.1000.12345.289.map +rsf.save …289.sav
  +server.port 29290 +rsf.auth dev +rsf.cfgdir none +rsf.lockstep 0.03125 +rsf.randlog
  out/det/<name>/randlog.jsonl +rsf.detfill out/det/<ref> +rsf.detids out/det/<ref>` (SIGINT after the
  last frame), then `target/sim/replay spawndiff out/det/<ref> out/det/<name> --frames <N>`. New ref:
  `OUT=out/det/<ref> FRAMES=<N> RSF_DET_RANDLOG=1 RSF_DET_SPAWNS=<N> tools/locked.sh vanilla
  tools/determinism-run.sh`. `RUST_LOG=info,rsf_server::populate=debug` logs each Validate reject.
- tmp-npc68/: `bootids.py` (boot uid takes by id), `ung.py` (UpdateNetworkGroup adds by id: det-invokereg
  'a' rows vs ours' trace), `ungtype.py` (same per prefab). tmp-npc69/: `addtype.py <vanilla> <ours>
  [method] [tmax]` (handler adds of one method per prefab and t), `statepre.py` (draw-state agreement;
  too coarse for visit order: that needs a capture with det-invokes.txt). tmp-npc55/: `ab3.sh`,
  `fresh.sh`, `guard.sh`, `under.py` (underground diff), `idgap.py`.
- Guard: 10 entries, `-j 2`, binary directly (coordinator: not 16).
- Vector capture: AI.md § Gen1 NPC brains (`SYSTEM=npc-combat`); world check: NPCS.md § Live brains;
  truth stage: docs/truth/TRUTH-EXTRACTOR.md (`RSF_TRUTH_ONLY=npcs`, `DEST=out/truth-stage/…`).

## Live queue

[port] = concrete port (take via port:queue when it lists it); [hunt] = divergence work, only if it
blocks a merge wave.

1. [hunt] f32 3775 divergence (out/npc68/sg6): vanilla's LootContainer.GenerateScrap scrap item, then
   ItemModEntity entities (salvaged_sword.entity 3800, binocular.entity 3821) missing, ours has pickaxe
   entities instead. Takes 1359/2350, kills 51/55. Start: `replay spawndiff` + `bootids.py … 3760 3830 32`.
2. [port] UpdateNetworkGroup movement gap (`ungtype.py out/npc55/vsup2 out/npc68/sg6
   out/npc68/sg6/server.log`): ScientistNPC2 41/290, ScientistNPC 12/165, RHIB 3/36, cargo plane 0/26,
   SupplyDrop 0/9, idle vehicles' rigid-body jitter re-adds (Bike 1/6, cars 1/3). Ours' senders don't
   move: RHIB BoatAI, crews parented to boats (Unity sets a child's hasChanged when its parent moves;
   ours compares the child's own pose), cargo plane on the handler, rigid-body settle. Port the movement.
3. [port] Regress doesn't install the InvokeHandler: every handler port (NPT body, timer families,
   removal timers) is measured only by det A/Bs. Fix: a handler in window replays, or a selective-gate
   det A/B set.
4. [port] Bench V5 (vehicles-vendor known.txt #63, #65): the buyboat broadcast reaches no spawner
   (`entity::broadcast::vis_entities_collide` over the bench's physics finds no VehicleSpawner).
   Vanilla's spawn draws 3: MotorRowboat.ServerInit, DecayEntity.ServerInit ×2.
5. [port] hasChanged readers: shopkeepers' boot `BasePlayer.MovePosition` (vanilla adds their
   UpdateNetworkGroup at boot, due 5; ours at the first tick, due 5.094: find the boot caller);
   BaseVehicle / DroppedItem / TimedExplosive `TransformChanged` overrides;
   WaterVolume.UpdateCachedTransform :212; MagnetSnap.FixedUpdate :18; `ValidBounds` /
   `OnInvalidPosition`. Vector field `transform.hasChanged` still reads false (position_tick_vector.rs);
   non-player NPT vectors Err "other types not ported": route them to position_net (`vector = skip`)
   once its state is settable.
6. [port] Timer families onto lockstep's InvokeHandler: weapons/, liquid/, base/building/entity/
   item_physics, farming ProcessResources (one family per commit, a det A/B each).
7. [port] Mic-stand place key: `determinism::place` (determinism/place.rs) child-hierarchy keys. Vanilla
   keys the static stand's IO child `/microphonestand.deployed.static (1)/…`; ours doesn't prefix the
   parent scene GO. Measure what else moves before changing the key scheme. (Stand → speaker order is
   PhysX pruner traversal, measured in data/fresh/mic-chains.toml; not this item.)
8. [port] `GlobalNetworkHandler.TrySendNetworkUpdate`: global entity data (fix-npc69 did cadence only).
9. [port] Spawn Validate TODOs (populate/validate.rs module doc): EnvironmentVolumeCheck,
   SpawnableBoundsBlocker, safe zones, WaterSystem.Collision ignores, CheckTopologyRadius.
10. [port] Bigmap (2000/2026) map entities: `entity/map_entities.rs` reads one `mapentities.json`; add
    world selection, then install out/truth-s10/mapentities.json (and out/truth-stage/npc3/bigmap/npcs.json
    monument zones) per world. Full regress after.
11. [port] Brain-host gaps (TODOs in code, NPCS.md § Live brains): ducking (flag only), gestures, safe
    zones, healing, scarecrow melee strike.
12. [hunt] Spawn stream vs out/det/sp3: last measured (fix-spawn10, 2026-11-12) takes 2366/2336, kills
    57/56; first divergence then was the ridablehorse blocking a BoundsCheck. Horse motion is ported
    since (crates/rsf-vehicle/src/horse_move.rs): re-run the idle spawndiff before trusting any of it.

Parked (hunt-era):
- social2-poi-s38 1e30 corpse: tools/replay frame grouping (same-conn packets µs apart → one frame);
  moves every entry, own branch + full regress.
- fix-npc14 leftovers: td2 c123 / sd c486 poses, crew divergence (`task bradley:world`).
- World check open items: scarecrow Chase/Attack, think-queue order probe.
- NPCDoorTriggerBox vectors (tunnel-door scenario); cargo-scientist / pet scenario for SetDestination's
  A* / base-nav branches.

## Breadth

- Split with fix-port-ai: it owns AIEvents, AIDesign(s), AIStateContainer, HumanNPC, NPCPlayer and all of
  AIInformationZone (its zone_life.rs `InfoZone`). fix-port-npc owns AIThinkManager, AIPoint, EntityTree's brain grid.
- fix-port-npc pass 1 (rsf-npc, new files only): `ai_point.rs` AIPoint.* (Unity-null users, `PointHost`),
  `think.rs` AIThinkManager.* + `ListHashSet` (`ThinkHost`: realtime, try_think, zone_budgeted_tick),
  `brain_grid.rs` EntityTree.AddBrain/RemoveBrain/NarrowPhaseReduce(List)/GetPlayersAndBrainsInSphere (`TreeHost`).
  Set empty; TODO(exact) 0. Not wired into rsf-server. Tag gotcha: an overload hint takes `List`, not ``List`1``.

- fix-port-airt (Gen1 runtime, rsf-npc new files): `nav_move.rs`, `move_host.rs` (BaseNavigator movement
  tick, `MoveHost: AgentHost`), `nav_aim.rs`, `brain_life.rs` (`LifeHost`), `brain_group.rs`,
  `npc_player.rs` (`NpcBody`, `ThrowBody`, `HurtInfo`), `npc_rules.rs`; tests `tests/breadth_npc.rs`.
  `Event` gained `owner`. Left: BaseAIBrain `IAISleepable.AllowedToSleep`/`SleepAI` (ported in
  brain_life.rs, untaggable: rsre can't name explicit interface methods). These types are pinned
  (`npcs`), so `port:queue` hides them. None of the new traits is implemented by rsf-server.

## Landed recently

- fix-npc69 (22ebd4f4): Spawn's `Invoke(SendGlobalNetworkUpdate, 0)` in `entity/global.rs`
  `spawn_finished`; `held::spawn_as` ends with SNUI. sg8 vs sg6: adds 0 → 435 (vanilla 438).
- fix-npc68 (batch 220): boot id gap fixed (`SpawnPins::boot`, restored `StartHealth` draw; sg5 ids equal
  through 3571); `RustNavDoorGates.gatesEnabled` vector static; `entity/position_net.rs` non-player
  NetworkPositionTick (sg6 adds 0 → 114, vanilla 602).

## Install at merge

None open: every handover-1 stage (npc12 … npc51 truth, npc24nav navtiles, npc28/npc39 colliders5) is
installed or superseded (cmp-checked 2026-11-21).

## Vanilla bugs kept (port as-is)

- `AIBrainSenses.GetNearest` last-in-range, `GetBestMovePointNear` 2048-slot buffer: AI.md § Gen1 NPC brains.
- `NPCDoorTriggerBox.OnTriggerEnter`: `layer & 17` (a value, not a mask bit).
- `FireBall.UpdateIsStationary`: merge extinguishes the merging fireball, not the merged ones.

## Gotchas

- A det A/B whose vanilla loaded a save needs `+rsf.save` (ours-fresh boots fresh without it).
- Det A/B pins come from the scenario's own vanilla run (`replay bootpins`).
- det-invokereg 'a' rows are queue adds at `t=`; ours' "invoke add" logs at ApplyAdds (a fixed-time
  handler's adds apply on InvokeHandler's next LateUpdate: compare dues, not t).
- A new component on NPCs/vehicles moves archetypes (query order): keep per-entity lockstep state on
  an existing resource.
- Invokes (boat AI, puzzle resets, spawn-group invokes, brain TickMovement) run only under lockstep's
  InvokeHandler; without it TickMovement falls back to a frame-driven 0.1 s clock (`Body::next_move`).
  `junk::spawned` needs the SpawnGroups resource (absent on 2000/2026).
- First think: `lastThinkTime` 0 → delta = Time.time. Default state is entered inside
  `base.InitializeAI`, before `PathFinder` is set.
- Most prefabs have empty `designs`: the brain's `defaultDesign` is the design.
- Out params (SamplePosition's hit) aren't recorded: the harness reads them off the next call.
- Probe toml edits only reach a capture booted after them; `RSF_NPC_VECTORS` must be absolute.
- A live-save replay window must take boot-only ids aside (`children/restored.rs` `boot_only`).
- Spawn-group roots get `children::spawn_for_group`, not `spawn_for`.
- A truth dir with old-format `vending.json` silently disables NPC vending installs.
- BoundsCheckEx compares the collider's layer *index* with the mask: any odd layer it queries rejects.
- A `ServerInit` that sets `limitNetworking` runs before vanilla's `UpdateNetworkGroup`: insert
  `LimitNetworking` directly, not `set_limit_networking` (that sends subscribers a destroy).
- mold "undefined symbol" in `librsf_server` with `CARGO_INCREMENTAL=0`: bad sccache entry; rebuild
  with `SCCACHE_RECACHE=1` after touching `crates/rsf-server/src/lib.rs`.
