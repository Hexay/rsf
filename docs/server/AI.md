# AI decision layers: Gen2 (`crates/rsf-ai`, `crates/rsf-nav`), Gen1 NPCs (`crates/rsf-npc`)

Port of vanilla's `Rust.Ai.Gen2` brains (build 26139947), engine-free, checked against vanilla's own
runs. The server runs it for live animals behind `+rsf.ai` (§ Server); replays pin animals
(docs/server/ANIMALS.md § Pins) except in `live_animals` entries. Recon: `research/ai/brain-map.md` (FSMs per species, states,
senses, prefab params, RNG sites), `research/ai/locomotion.md` (navmesh), `research/ai/tooling.md`.

## Ported

| Family | Where | Check |
|---|---|---|
| FSMComponent: hierarchy, tick/end/failure transitions, inherited self, >3 changes deferred, refresh 0.5 s / fast, slow-transition 1 s cache | `fsm/` | life oracle |
| Transitions: And/Or/Not (in-place invert), RandomChance, ElapsedTime(Randomized), Cooldown, Triggerable, TriggeredWithin, Dead, AlwaysValid | `fsm/trans.rs` | life oracle |
| BasicAnimalFsm graph (bear, polar bear, boar, stag, chicken), in add order | `animal/basic.rs` | life oracle |
| CritterAnimalFSM graph (rabbit, squirrel, crabs; patrol off), Deactivate / PlayRandomAnimation / Interested bodies, NoPlayerConnections, RecentlyHurt, IsInterestingLocation guards; prefab fields from its `InitShared` record | `animal/critter{,_states}.rs`, server `brain/critter.rs` | unit (`tests/critter_fsm.rs`), npcw1 poses (rabbit death, critters' deactivated poses) |
| State bodies: MontageLoop (Idle/Sleep), Roam (`TrySetRoamDestination`), Bite (`ScheduleDamage`), MoveToTarget + Chase override (no-path turn), Flee (`MoveAway` scoring, attempts, water), Dead (`PlayDeathAnim` clip choice, `StartRagdoll` delay) | `animal/{states,chase,dead,eqs}.rs`, run by `animal/bodies.rs` | life oracle (args of every engine call, `DoDamage`/`StartRagdoll` frame) |
| Agent: SetDestination, path following, speed/acceleration, pause, `isOnNavMesh`, `hasPath`, rotation | `agent/` | life oracle: position, next position, rotation, speed, `followingPath` at every tick |
| Montage clock (`RootMotionPlayer.PlayServerState.Step`) | `montage.rs` | life oracle (`isPlaying`, remaining) |
| Guards: IsHealthBelow, HasTarget, IsAfraidOfTarget, TargetIsInSafeZone, IsTargetInWater (non-players), TargetInRange (no player prediction), IsNavmeshReady | `life/script.rs` (oracle host), `rsf-server animal/brain/host.rs` | life oracle |
| Senses: NPCTeam stances, CanTarget, FindTarget, ShouldRefreshFast, NoteAttacker, TrySetTarget, TickTargeting (score + `BaseEntity.Distance` = OBB closest point) | `senses.rs` | life oracle |
| Sight: `SenseComponent.Tick` (refresh interval, sphere query, `UpdateEntityVisibility` → `IsInAnyRange` cone/rectangle/touch, LOS for players, clarity), `VisibilityStatus` upkeep and forgetting, Dictionary slot order, Hurt's simulated sighting | `vision/` | sight oracle |
| Scientist2FSM graph (`InitShared`, `AddTickBranchingTrans`, shared guard instances), State_Patrol (`TrySetPatrolDestination`), State_PatrolIdle, `overrideDirectionWS` rotation | `scientist/`, `agent/tick.rs` | unit (`tests/scientist.rs`); server host § Scientist2, npcw1 poses |
| Blackboard, NPCEncounterTimer | `blackboard.rs`, `encounter.rs` | unit |
| `UnityEngine.Random` (xorshift128) | `rng.rs` | life oracle (state after every call) |
| Navmesh queries, corridors (`RecastWrapper.Corridor*`), runtime tile/door edits, tile builds | `rsf-nav` | nav oracle, `+rsf.navtiles` |

Not ported: Scientist2's target states (Search, Rush, DogFight, cover, PopOut, Flank, grenades,
Surprised) and its target guards' bodies, the `isScientist` eye-facing rotation; hearing, food/fire detection, allies; the eye transform's matrix → quaternion step
(≤ 2 ulps of clarity); Wolf2 FSM, FrogFSM's stopIdle, the critters' patrol branch and hearing
(`Trans_LoudNoiseNearby` false), steering agents' `RotateTowardsFlat`.

## Oracles

- **Life oracle** (`cargo test -p rsf-ai --test lives -- --nocapture`; needs libRustNative + the
  start navmesh, else `RSF_AI_NO_LOCO` mode answers the agent): each animal's recorded life
  re-runs through the port; calls into unported code are answered from the records and tallied
  (`recorded answers`, ratchets `MAX_ANSWERS` / `_NO_LOCO`), everything else must match bit for
  bit. Still answered: favored terrain and water depth (the oracle has no map layers; the server
  computes both), `CanReachTarget`/`HasStraightPathToTarget`, `StartRagdoll`'s loot draws.
  Data: `data/ai-lives/` — `basic.jsonl` (lives), `nav.jsonl` (navmesh calls), `clock.jsonl`
  (frame clock), `ticks.jsonl` (vanilla's agent at each tick entry), plus
  `data/ai/prefabs-26139947.jsonl` (per-class FSM/agent/state params, the server's `rsf.ai`).
  Classes no capture saw (Panther/Tiger `TigerFSM`, Wolf2, Crocodile …): truth `gen2.json`
  (tools/truth `Gen2Dump.cs`: every FSM prefab's FSM, senses, agent, encounter, blackboard fields).
  Capture and trim: research/ai-handover.md.
- **Sight oracle** (`cargo test -p rsf-ai --test vision -- --nocapture`): every sense tick that ran
  in `data/ai-lives/vision.jsonl` (`ai-vision`, research/ai-handover.md) re-runs from its entry
  snapshot; memory (keys in order, every field's bits), target and next refresh must equal
  vanilla's. Known gaps (dictionary free list after a removal, eye-rotation ulps) are tallied
  and capped at 1 %. The capture had no players: the LOS/player paths are unchecked.
- **Window oracle** (`replay aicmp`, § Trace and mid-life restore): ours' live brains against a
  repro window's vanilla state entries (regress `ai5-roam`, `ai5-roam-warm`, `ai6-roam`, `ai7-roam`
  (first with the senses target `other`), `ai8-*`, `ai9-bears` (bear deaths), `ai9-wolves` (Wolf2 combat, CircleDynamic); `regress pin … --live`; script
  data/repro/animals.txt; needs this branch's tap, `TAP_BIN=out/tap-bin/<own>`).
- **Nav oracle** (`cargo test -p rsf-nav --test oracle`): vanilla's `RustNavmesh` calls, recorded
  by tools/tap `NavTap.cs` (`RSF_TAP_NAV=1`). At the det start frame `NavTileTap.cs` saves the
  default navmesh (→ `out/nav/ai3c-start-26139947.navmesh`; data and navmesh must come from the
  same capture) and logs every `AddTile`, `FailTile` and door-flag write; the oracle replays them in
  seq order. All calls exact.

## Locomotion boundary

Vanilla does not use Unity's navmesh: every query goes to Facepunch's native Recast/Detour fork
`libRustNative.so` through `RecastWrapper`; rsf-nav loads that library from the player's install
(never shipped). Ours' agent port drives it as vanilla does.

- Captured animals run the unbatched `RustNavMeshAgent.MoveInternal` (`TryQueuePathFollowing`
  refuses them; cause not found), so the exact path is managed + UnityPlayer math:
  native `Quaternion.LookRotation`, Mono `RotateTowards` (double `Angle`) over UnityPlayer's slerp
  (nlerp from dot ≥ 0.95), the transform write's normalize (inferred from data), Mono double
  magnitudes (`agent/rotation.rs`, sequences' addresses in its header). Bit-exact on every tick.
- The Burst `MovementTransformJob` path (Sleef acos/sin, pairwise dots) is implemented from
  `lib_burst_generated.so` but no capture exercises it: unverified.
- A ref's salt counts the tile's runtime rebuilds; map refs by tile + poly (`ours_ref`).
- `Agent.enabled` (navigator `SetNavMeshEnabled`): OnDisable resets the path and the agent stops
  ticking (its `currentSpeed` is kept); OnEnable rebinds at the body (`Agent::enable`), not at the
  old `next`. `destination` without a path is `next` (the navigator's arrival `Stop` reads it).
- Not ported: door-gate poly flags (`RustNavDoorGates`; bake volumes: § Tile builds), root motion
  of death/attack clips.

## Tile builds

`BackgroundTileBuilder` on the sim thread (`rsf-server npc/navbuild`, rsf-nav `build`):
- Grid, params, bounds: the loaded file's `ManagedNavPayload` (lo-res cs 1/3 × 32, hi-res
  cs 1/12 × 128 on 1000/12345); Unity `Bounds` math with Mono double statements (`build/params.rs`).
- Collect (`collect.rs`): the expanded tile box's colliders in mask 1629585665 — map statics and
  world-generation meshes indexed at load (`statics.rs`, `localToWorldMatrix` composed leaf up,
  conservative AABBs), then live entities' prefab colliders (stage meshes applied); tree entities
  skipped. Hi-res when the box meets a tunnel region (each "Dungeon" placement's collider bounds),
  a monument-tagged Prevent_Building collider, or a building block.
- Build (`build/tile.rs`): `ExtractTerrainGeometry` (height + alpha samplers), sources'
  triangles (boxes for primitives), then the native chain `ComputeTriangleYExtent` →
  `CreateHeightFieldRaw` → `CreateCompactHeightField` → `CreatePolymesh` → `CreateDetailPolymesh`
  → `CreateNavData` from the install's libRustNative.
- Queue (`queue.rs`): requests from the spawn/kill hooks (`hooks.rs`) collect and land in the same
  end-of-frame tick; a re-request supersedes. Vanilla's workers and ms budgets are wall-clock.
  `IsTileFarFromShore` fails a tile at enqueue (truth shore map, not in a tunnel region).
  `+rsf.navtiles.sync 1`: each request builds and lands at once (after the requesting
  `ServerInit`), as det captures run: tools/tap `DetMode` forces `synchronous`.
- Overlap (`overlap.rs`): AABB, then a SAT of the collider's boxes/triangles against the tile box
  (an AABB-only hit widens the tile's y extent in the header).
- Vehicles (`settle.rs`): moved > 1 m → `CheckNavmeshSettled` (1 s, 0.25 s) → old and new bounds.
- Check: `navbuild_statics` (ignored test) rebuilds npcw7's boot tiles from statics alone;
  `+rsf.navtiles` compares every landing and FailTile in the world check; `RSF_NAVTILES_DUMP=<dir>`
  writes differing pairs. Recast input per build (`DumpTileGeometry` v3): ours `RSF_NAVGEO_DUMP=<dir>`
  (`build/geo.rs`), vanilla's det capture `RSF_TAP_NAVGEO=<dir>` (tools/tap `NavTileTap`), both
  `f<frame>_<tx>_<ty>_<seq>.geo`; `tools/navgeo-cmp.py` lists the triangles only one side has.
- Door gates: truth `doornav.json` (tools/truth `DoorNavDump`: per Door prefab its
  `InitializeNavGate` result — gate, NPC-openable, aperture, leaf rest slabs, each collider's
  door-local bounds and moving flag; per world door its matrix, raw aperture and `GetBakeVolumes`).
  The raw aperture is measured per instance through world matrices (ulps differ by pose); leaf
  slabs come from the prefab's first measurement (`navGateCacheByPrefab`). `build/doors.rs`
  (`RefreshNavAperture`, `TryGetNavDoorwayBakeVolume`, `BuildDoorVolume`, `BuildBakeVolumes`) is
  bit-exact on all world gate doors (`bake_volumes_match_vanilla`, ignored).
- Collect (`navbuild/gates.rs`, from `<truth>/doornav.json`): a gate door's moving colliders
  (matched to library parts by door-local shape centre) and every collider of an NPC-openable
  non-gate door are not sources; gate doors join the tile's set from the overlap, then
  `CollectGateDoorsReaching` (32 m `doorGrid` cells, reach +6, write bounds); their
  `GetBakeVolumes` (all leaves, then all doorways) go to the build. Per-instance raw apertures
  come from the dump's world doors (by position), else the prefab's.
- Area 62 (`navbuild/modvol.rs`, from `<truth>/modvol.json`, tools/truth `ModVolDump`): colliders
  under a `RustNavmeshModifierVolume` (self or ancestor) are `forceUnwalkable`. Map statics match
  the dump's live entity-less volumes by world shape centre, entity parts the prefab's colliders
  by root-local centre (prefab-asset `enabled` is always false: ignored).
- Source order matters: same triangles in another source order give other tile bytes (vanilla =
  `OverlapBounds` = PhysX pruner order; ours = statics index order, then entities by net id).
- Terrain: `HeightSampler.SampleRow` keeps its local `num` in double (Mono), `BeginRow` narrows;
  `navbuild_terrain` (ignored) is exact on all npcw8 dumps.
- Deep sea: tiles centred in `DeepSeaBounds` sample `deepSeaHeights` (EVENTS.md § Deep sea). A
  prefab's baked colliders under an embedded `TreeEntity` child (island palms) are the child's,
  so they are skipped like it (`collect::skipped_embedded`).
- TODO: `MonumentBlocker`.

### Independent navmeshes

`IndependantNavmesh` (oil rigs, underwater labs, mission dungeons): its own `RustNavmesh` over
`GetBounds()` (= `OBB(position, size, rotation).ToBounds()`), the default's build params, built by
the same `BackgroundTileBuilder` pipeline. Data: `<truth>/indnav.json` (tools/truth `IndNavDump`:
live transforms, `size`, `canMove`/`forceHiRes`/`buildOnEnable`, owning entity, built tiles with
data when the dump runs after the build); registry `navbuild/indnav.rs` (missing = none).
`RustNavigation.RebuildTilesInBounds` rebuilds the independents in bounds first (moving ones
refuse), then the default; their `AddTile` → `RustNavDoorGates.OnTileBuilt` queues doors in the
tile's region (10 m) for the default's `FlushTileReasserts`, and `Rebuild` ends with
`ReassertInBounds(bounds)`. npcw7's lab/rig door writes (all 0 polys on the default) come from
these. Ours (`queue.rs`): `TileBuilder` holds the registry; boot `Rebuild` queues every
independent tile row by row at `navbuild::start`, requests route independents first, builds use
the navmesh's grid and `ForceHiRes`, and a built tile only feeds `OnTileBuilt` (its grid).
`ReassertInBounds` is skipped (vanilla's ran before the det start save). The det start save gates
only the default navmesh's landings (`rsf.navtiles.gate`); independents land through it.
Boot timing pin: vanilla lands its still-pending boot tiles over det ticks 1–10 (wall-clock
`addTileBudgetMs`/`collectBudgetMs` and worker latency, unseedable). The `navtiles` bin keeps the
independents' AddTile/FailTile frames (no data) in navtiles.jsonl; with a gate, `boot_pinned`
queues only the tiles landed before it, each due at vanilla's frame (others landed before the
save). Without the records, every tile queues and lands on the first tick.
Native independent navmeshes: `NavMesh::empty` (`CreateEmptyNavMesh`, lo-res params,
world-space for static ones) in `NpcAi.ind`; helper queries route by
`IndependantNavmesh.FindNavmeshAtPosition`, NPC agents bind at spawn (`agent::bind_at`,
`Body.bound`). Rebinds: OnEnable and an unanchored `isOnNavMesh` go through the host's
`BindNavmeshAt`; the tick's anchor loss (`EnsureAnchorValidAfterTileRebuild` → `TryBindNavmesh`)
stops the tick there when `defer_rebind` is set (`rebind_pending`), the host binds at the body
and `Agent::resume_tick` finishes it on that mesh (rsf-ai `agent/bind.rs`; Gen1 NPCs opt in;
`CalculatePath`'s own anchor check still rebinds on the bound mesh). Moving navmeshes
(`canMove`): `Agent.space` (`agent/space.rs`, `IndependantNavmesh.Transform*`: build-time and
current matrices, two Mono multiplies each way) places the body and the look direction; the host
supplies the matrices: `navbuild/space.rs` (`buildTimeTransform` = TRS, its `inverse` = native
`InvertMatrix4x4_Full`, Mesa Gauss-Jordan f32, `worldToLocalMatrix` = `Rᵀ`, `Rᵀ·(−p)`; bit-exact
vs probe out/npc37/vxform), carried as `IndMesh.space` and `Navs::space(bound)`. Every
`SamplePosition` / bind / sync on such a mesh rounds through the transforms, so a ghost scientist's
spawn ends two round trips (sample, then the agent's OnEnable sync) off the raw navmesh point.
Runtime registration (`navbuild/runtime.rs`, `RustNavigation.AddNavmesh`/`RemoveNavmesh`):
`buildOnEnable` entity prefabs (indnav.json `prefabs`: the ghost ships, `canMove` → built and
landed synchronously at spawn, `runtime::on_enable` right after the entity's colliders are placed:
a build from the `Networkable` hook saw no ship geometry, every tile NoGeometry) and deep sea islands (EVENTS.md § Deep sea; tiles queued row by
row) append to the registry; a kill marks the slot removed (indices are shared with `NpcAi.ind`).
API (all no-ops without `rsf.npc.live` navigation, `runtime::live`): `nav_at(world, e, pos, rot,
size, can_move, hi_res)` builds an `IndNav` over entity `e`'s node (prefab-space pose);
`add(world, nav, synchronous) -> Option<usize>`; `remove(world, i)`; `is_built(world, i)`;
`building_at(world, p)` (`FindNavmeshAtPosition` + `!IsBuilt`); `OwnNav(i)` on the registering
entity. Moving navmeshes build in world space at the spawn pose (`buildTimeTransform` = the pose
then); ours never move after it, so the current matrices are the build ones.

## Server

`+rsf.ai data/ai/prefabs-26139947.jsonl +rsf.navmesh <file> +rsf.rustnative <libRustNative.so>`:
`animal::brain` gives every non-puppet, live animal of a covered class a `Brain` (graph + bodies +
agent + senses + montage player) and ticks it per frame after the puppets: FSM, agent, montage
clock; the agent's pose → transform, colliders, grid group, position update; montages →
`CL_PlayMontageDelayed` (arg `Animator.StringToHash` = CRC-32 of the clip name, checked against
pinned RPCs) / `CL_StopMontage`. Favored terrain = topology/biome layers, water = water layer.
Without a navmesh the graph waits in `WaitForNavmesh`, as vanilla.

- Senses (`brain/sight.rs`): before the FSM tick, a due bite invoke, then the sense tick when its
  refresh is due over the frame's player/brain grid (32 m cells; order within a cell by net id,
  vanilla's is HashSet order); LOS = game physics, mask 1218519041; safe zones
  (`safe_zone_trigger::entity_in_safe_zone`); no smoke, vehicles or `Reserved3` combat flag. Targets feed every guard (HasTarget … CanReachTarget).
  Unbrained classes' teams (`PUPPET_TEAMS`: Wolf2 = NPCTeam_Wolf, as vision.jsonl records it) make
  boars and stags fear pinned wolves.
- Bite (`brain/bite.rs`): `DoDamage` at the invoke time, range from `ServerPosition` +
  `AttackOffset`, `OnAttacked(Damage, Bite)`. Hurt (`brain/hurt.rs`): `BaseNPC2.Hurt` →
  NoteAttacker, simulated sighting, `AttackedTrans` + forced tick.
- Death (`brain/death.rs`): `OnDied` keeps the animal and triggers `DeathTrans`; `State_Dead`
  plays its clip and invokes `StartRagdoll` (corpse, `Kill` 0.5 s later). On the dedicated
  server every captured `State_Dead` (all five classes; ai8/ai9 hunt probes) has no death
  `RootMotionData`, so `PlayDeathAnim` ragdolls at once: vanilla's corpse spawns 40–90 ms after
  the last pose (botfarm ai8/r2). The corpse's rigidbody: docs/server/ANIMALS.md.
- Work queues (`brain/queue.rs`): vanilla runs senses + FSM tick from `TickFSMWorkQueue` with a
  wall-clock budget (`ai.critters_frametime` 0.2 ms, `ai.fsm_frametime` 1 ms): a costly tick (a
  wake) leaves the next FSMs to the next frame (ai11 r2: 12669 wakes one frame after 12668).
  This is a pin, not a port: the stop follows `Stopwatch` wall time (probe overhead included),
  which no seed reproduces. Live, all run every frame (a server under budget); replays skip what
  tap FsmQueueTap recorded (`fsm_skip`). Locomotion and montages run every frame either way.
  Brains read vanilla's `Time.time` (`clocks::vanilla::time`, docs/net/replay/STATEDIFF.md § Watch) and make one
  pass per vanilla instant.
- Random: every draw goes through `rand` sites (`Type.Method`, own stream, pins, draw log); the
  host borrows the draw resources (`rand::lend`).
- Navmeshes: `out/nav/proceduralmap.1000.12345.289.navmesh`, `…2000.2026.289.navmesh`
  (`tools/map-sav.sh`).

Pin drop: regress entries with `live_animals = true` run `+rsf.ai.live 1`; only captures with
`gen2_state` records may carry it (docs/net/replay/REGRESS.md § Regression set). Old captures (a trial passed 36 of
156) mostly gain `destroy/spawn <animal>(other)` diffs: ours roams elsewhere than vanilla's animal.

### Scientist2 (`npc/sci2/`, `+rsf.npc.live 1`)

Every `ScientistNPC2` (oil rig spawners; puzzle reset respawn) gets a `Sci2Brain` at its first frame:
Scientist2FSM graph, agent bound where it stands (`Navs::bind_at`: the rig's static independent
navmesh), prefab agent values in `sci2::agent_params` (capture deepsea-npc32). Per frame, ascending
net id, after the Gen1 brains: FSM tick then agent tick (vanilla's `FSMComponent.BudgetedUpdate`
then `RustNavMeshAgent.TickEnabledComponents`; DetClock runs every queued FSM), lockstep's clock.
The host owns the world for the tick (`std::mem::take`) and the bound navmesh (moved out of
`NpcAi`). Not wired: senses (HasTarget false, so every target branch short-circuits), blackboard,
`NpcZone`s (no truth dump: every point inside), `TryOpenDoors`, the `isScientist` eye rotation,
networked anim flags, moving nav spaces (ghost ships).
Sleep (`npc/entity_zones.rs`, npcs.json `entityZones`: an entity prefab's own AIInformationZones and
WakeAIZs, root space): a ghost ship's zone sleeps at spawn (its WakeAIZ's Init) and every scientist
spawning in it registers asleep (`NpcSleepingComponent`: no FSM or agent tick, Limbo), so vanilla's
ghost scientists stand on their spawn sample (probe `SetSleeping`, out/npc36/vghost3). A non-NPC
player inside the 500 m sphere wakes them; the WakeAIZ invoke's jitter draw is not ported.
Spawn: `SpawnGroup.GetSpawnPoint` samples a Gen2 prefab's point on the navmesh (2 m,
`events_api::navmesh_hit`), else the next point.
Score (`tests/npc_world_sci2.rs`, printed by `task npc:world`): ours' pose after each tick vs
npcw1's det-invokes `NetworkPositionTick ScientistNPC2` rows, ids paired by spawn pose (vanilla's
`SendGlobalNetworkUpdate` row). `RSF_SCI2_ID=<vanilla id>` prints one scientist's first stray.
The respawn's ids match vanilla's only with the det start's sorted `GetSpawnGroups`
(EVENTS.md § Puzzles).

## Trace and mid-life restore

- `+rsf.ai.trace <file>` (regress live runs: `<last>/aitrace.jsonl`): each brain's state changes
  and, while moving, its pose every 0.5 s (`brain/trace.rs`). `replay aicmp <last-dir>` compares
  it with vanilla: pinned tracks (path lengths, first stray > 2 m), `gen2_state` entries matched
  ±0.5 s, roam destinations apart.
- Capture side (tools/tap): HerdTap writes `gen2_state` per Gen2 `SetState` (pose, `target` =
  agent destination, `s0` = Random state before the entry) and re-writes every live animal's last
  one at each `rsf.mark` (wild Gen2 animals are not saved; a window slice starts at its save).
  RandTap records the Gen2 draw sites tagged `ent`; draws.rs keys them per animal and the brain
  ticks inside `rand::with_scope(uid)`, so cross-animal tick order does not matter.
- Restore (`brain/restore.rs`): an animal's last entry before the start save is re-entered from
  its pose with its `s0` (`Host::forced`), roam `home` and senses target (`other`), FSM clock at
  the entry, and the senses' tick phase (`sense`: `nextRefreshTime`, `LastTickTime`, written by
  HerdTap's re-write at each `rsf.mark`, captures since fix-ai8); a moving agent then walks
  vanilla's recorded frames up to the save (without frames: jumps to the current pose and
  re-paths, `Agent::relocate`). The FSM's next refresh follows vanilla's ticks over those frames
  (a forced tick the frame after the entry, then every 0.5 s), else every restored brain shares
  ours' restore phase. A restored `Roam` from a capture without `home` (before fix-ai6) keeps
  vanilla's recorded `target` (`Agent::retarget`): without home, ours' scoring picks elsewhere
  (ai5-roam-warm bear 26242: 0/11 → 11/11 states). An animal first recorded after the save (its state then is unknown)
  waits until that entry and enters it from its own pose.
- Puppets' hidden stretches (`animal::shadow`): a pinned animal no viewer sees yet (no `start`)
  or that left to Limbo follows its `gen2_state` poses, as after its track ends; before, ours
  held it at its first sighting (ai7-roam: wolves stood next to bear 28806 15 s early).
- Navmesh: vanilla builds its own at boot, and donut sampling differs on another one. Repro
  windows copy it as `window.navmesh`; `regress pin` pins it and live runs load it (else
  `out/nav/<map>.navmesh`).
- Prefab states the oracle capture lacked (Sleep, Chicken Idle) come from a warm-vanilla probe
  capture: `data/vector-probes/ai-states.toml` → `ai-prefab-states` (research/ai-handover.md).
- `rsf.ai.live`: an animal spawned inside the window drops its pins when its brain attaches
  (`puppet::release`).

## Gen1 NPC brains (`crates/rsf-npc`)

Port of `BaseAIBrain` with `UseAIDesign` (HumanNPC: scientists, tunnel/underwater dwellers, bandit
guards; ScarecrowNPC). Recon: `research/ai/human-brain-map.md` (think loop, designs, events,
senses, Random sites), `research/ai/human-nav-weapons.md` (navigator, aim/fire, doors, zones).
Replays still puppet NPCs; the server runs these brains behind `+rsf.npc.live` (docs/server/NPCS.md
§ Live brains; next: research/npc-handover.md).

| Piece | Where |
|---|---|
| `AIDesign` from the install's `cfg/ai/<Filename>` (rsf-proto codec), containers in file order | `design.rs` (`tests/designs.rs`: all 34 decode) |
| `BaseAIEvent` + all 27 subclasses (rates, Reset draws, Execute) | `event.rs`, `event_input.rs` |
| `AIEvents.Tick` (And blocks, first passing trigger wins), `AIMemory` banks | `events.rs`, `memory.rs` |
| `Think`, `SwitchToState` (both overloads, `OnStateChanged` → Relaxed), aggression timer, blinding | `brain.rs` |
| ScientistBrain states (Chase, Combat, CombatStationary, Cover, TakeCover, Roam, Dismounted, MoveToVector3, Blinded, KillSelf, MountAPC) + base FollowPath / MoveTowards / NavigateHome / Mounted / Flee | `scientist.rs`, `scientist_move.rs`, `base_states.rs` |
| ScarecrowBrain states (Idle, Chase + beancans, Attack, Roam, BaseFlee) | `scarecrow.rs` |
| Senses: `AIBrainSenses` Update/AiCaresAbout (incl. `CanLastNoiseBeHeard`)/known-players LOS, `SimpleAIMemory`, GetNearest* (vanilla's "last in range" bug kept), `HumanNPC.GetBestTarget` | `senses.rs`, `sense_memory.rs`, `sense_query.rs` |
| `BaseNavigator` destination layer: SetDestination (both overloads; NavMesh branch only), SampleDestination, SetCurrentNavigationType, SetNavMeshEnabled, PlaceOnNavMesh, Warp, Stop, over `AgentHost` (rsf-ai's agent on the server) | `navigator.rs` |
| Fire timeline: `HumanNPC.TickAttack`, `NPCPlayer.ShotTest`/`TriggerDown`/`CancelBurst` over `Arms` (the shot = `ServerUse`, engine) | `weapons.rs` |
| `AIInformationZone.GetBestMovePointNear` (returnRandom's 2048-slot buffer bug kept) / `GetBestCoverPoint` (straight distance: `distancesToCover` never filled) over `zone::ZoneHost`; `AIInformationGrid` Init, cells, shared result buffers | `zone.rs`, `zone_grid.rs` |
| `HumanPathFinder.GetBestRoamPoint` over the same `ZoneHost` | `roam_point.rs` |
| `BasePathFinder` GetRandomPositionAround, GetPointOnCircle, GetBestRoamPosition(+FromAnchor), GetBestFleePosition/TestFleeDirection over `path_finder::PathHost` (navmesh sample + terrain/water predicates) | `path_finder.rs` |
| `NPCPlayer.TryUseThrownWeapon` (both overloads), `HasThrownItemCooldown` over `thrown::ThrowHost`; `AttemptReload` + `CanReload` overrides over `reload::ReloadHost`; Random by site: `draws::Draws` | `thrown.rs`, `reload.rs`, `draws.rs` |
| Prefab brain/navigator config from truth `npcs.json` | `prefab.rs` |
| `NPCDoorTriggerBox` OnTriggerEnter / TryOpenDoorFor (no vectors yet) | `crates/rsf-deploy` `doors::npc_trigger` |

The engine is two traits: `host::Host` (clock, Random, entity facts, senses, `IAIAttack`) and
`nav::Nav` (`BaseNavigator`, `HumanPathFinder`, `AIInformationZone` points, HumanNPC actions),
plus `nav::FleeNav` (roam/flee positions, stopping distance, the scarecrow's attack side) and
`senses::SenseHost` (grids, entity facts, sight).

**Oracle** (`cargo test -p rsf-npc --test vectors -- --nocapture`, in `task vectors`;
`RSF_NPC_VECTORS=<dir>` another capture, `RSF_NPC_ALL=1` every failure): `HumanNPC.ServerThink`
vectors (`data/vector-probes/npc.toml`, scenario `data/scenarios/npc-combat.txt`, `SYSTEM=npc-combat
tools/vectors-run.sh`) carry the brain's fields on the NPC's node (`Brain.…`); every engine leaf is
answered from the recorded callees, whose own `rng` the port resumes from (rsf-vectors `Call.rng`).
One port per family in `src/vector/`: ServerThink (`mod.rs`), senses (`senses.rs`, `this` = the
id-less senses node, rsf-vectors `Observed::this_node`), `best_target.rs`, `navigator.rs`, `attack.rs`.
Gotchas:
- `AIMemoryBank.Set` / `TimeSinceThreat` read the wall clock (tap `rrt`): which slots get stamped
  is checked, not the stamp. Senses stamps (`LastThreatTimestamp`, LOS) use the det realtime `clk[1]`.
- After a switch the entered state's unwritten fields and its events' `ShouldExecute` are leftovers
  of its last activation (vanilla's post, else pre).
- An entity first sensed in the think exists only in post: `Oracle::node` falls back to it.
  Destroyed entities stay in `Memory.All` as null (`DEAD`); `Memory.LOS.*` is a HashSet, compared sorted.
- A probe whose `state` reads another probed getter re-enters it and nests bogus callees: the
  navigator probe must not read `Agent.isOnNavMesh` (nested reads are answered `true`).
- `AttackEntity.ServerUse` never binds as a probe: the shot's recorded callees are copied up to
  TriggerDown's next own call; rng and invokes after a shot come from post.
- AI scene objects travel as `{iid, pos, r, wait}` (tap `ProbeValue`).
Capture npc8 (same recipe; zone / path-finder / throw / reload probes carry state): 6289 pass / 0
fail / 90 skip, incl. GetBestMovePointNear 72, GetBestCoverPoint 10, GetBestRoamPoint 140,
GetRandomPositionAround 100, GetBestRoamPosition 17 / FromAnchor 79, GetBestFleePosition 14,
TryUseThrownWeapon 26, AttemptReload 5. Unexercised: zone grids (no npc8 zone has one) and
`returnRandom`. Capture npc7 (FRAMES=4800, `--cap 3000 --per-shape 40`): 5674 pass / 0 fail / 551 skip
(ServerThink human 1280 + scarecrow 944 incl. Attack/Flee, Senses Update 1588 / AiCaresAbout 293 /
GetNearestTarget 130, GetBestTarget 476, SetDestination 233 + Stop 80, AttackTick 278,
TriggerDown 372; skips = the SetDestination NavigationSpeed overload, checked through its float call,
and leaves vanilla never recorded). Checked in (`data/vectors`): a pick per (design, state,
callee-shape) bucket, all passing. Truth `npcs.json` (`tools/truth/src/NpcDump.cs`) →
`prefab::parse_all`, `tests/prefabs.rs` (`RSF_NPC_TRUTH`: every Scientist/Scarecrow prefab has a design
that decodes). Next: research/npc-handover.md.

## Next

Queue and live-animal leads: research/ai-handover.md § Live queue.
1. Capture `State_Dead` (death clips) for bear, boar, stag, polar bear; players in a sight
   capture (LOS, watched/aimed paths).
2. Wolf2/critter FSMs; `MoveInternal` steering (`RotateTowardsFlat`).
