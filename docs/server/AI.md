# AI decision layers: Gen2 (`crates/rsf-ai`, `crates/rsf-nav`), Gen1 NPCs (`crates/rsf-npc`)

Port of vanilla's `Rust.Ai.Gen2` brains (build 26139947), engine-free, checked against vanilla's own
runs. The server runs it for live animals behind `+rsf.ai` (§ Server); replays pin animals
(docs/server/ANIMALS.md § Pins) except in `live_animals` entries. Recon: `research/ai/brain-map.md` (FSMs per species, states,
RNG sites; senses and prefab params in `research/ai/gen2-senses.md`), `research/ai/locomotion.md` (navmesh).

Parts:
- docs/server/AI-PORTED.md — what is ported where (Gen2 families, Gen1 pieces), not ported, next.
- Animals' damage/corpses/pins: docs/server/ANIMALS.md; Gen1 NPCs' server side: docs/server/NPCS.md.

## Oracles

- **Life oracle** (`cargo test -p rsf-ai --test ai lives -- --nocapture`; needs libRustNative + the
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
- **Sight oracle** (`cargo test -p rsf-ai --test ai vision -- --nocapture`): every sense tick that ran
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
- Queue (`queue.rs`): requests from the spawn/kill hooks (`hooks.rs`); a re-request supersedes. With a gate, a
  check or lockstep they collect and land in the same end-of-frame tick. A live server (`queue/background.rs`,
  `bake.rs`, `worker.rs`) has them built by vanilla's `numThreads` 4 low-priority threads, independents' tiles too;
  a tick lands for 2 ms (`addTileBudgetMs`) and collects for 1 ms (`collectBudgetMs`) at most, and agents see a tile
  once it has landed. Only moving navmeshes (`synchronous`) build in place.
  `IsTileFarFromShore` fails a tile at enqueue (truth shore map, not in a tunnel region).
  `+rsf.navtiles.sync 1`: each request builds and lands at once (after the requesting
  `ServerInit`), as det captures run: tools/tap `DetMode` forces `synchronous`.
- No `rsf.navmesh` given, NPCs live, no lockstep: the navmesh starts empty and the same threads build every tile
  while the server runs, as `RebuildDefaultNavmesh`, the independents' first; the map's statics are the workers' to find (`cells.rs`). Tiles land in
  request order; one asked for again drops its pending build and lands last. Until every tile has landed once (`NavMesh::is_built`, vanilla's `IsBuilt`) nothing samples it: animals
  stay in `WaitForNavMesh`, and NPC spawners ask again every 5 s (`deep_sea_nav::waiting_for_nav_mesh`).
- Overlap (`overlap.rs`): AABB, then a SAT of the collider's boxes/triangles against the tile box
  (an AABB-only hit widens the tile's y extent in the header).
- Vehicles (`settle.rs`): moved > 1 m → `CheckNavmeshSettled` (1 s, 0.25 s) → old and new bounds.
- Check: `navbuild_statics` (ignored test) rebuilds the boot tiles from statics alone (capture: docs/net/PROBES.md § World check);
  `+rsf.navtiles` compares every landing and FailTile in the world check; `RSF_NAVTILES_DUMP=<dir>`
  writes differing pairs. Recast input per build (`DumpTileGeometry` v3): ours `RSF_NAVGEO_DUMP=<dir>`
  (`build/geo.rs`), vanilla's det capture `RSF_TAP_NAVGEO=<dir>` (tools/tap `NavTileTap`), both
  `f<frame>_<tx>_<ty>_<seq>.geo`.
- Door gates: truth `doornav.<size>.<seed>.json` (tools/truth `DoorNavDump`: per Door prefab its
  `InitializeNavGate` result — gate, NPC-openable, aperture, leaf rest slabs, each collider's
  door-local bounds and moving flag; per world door its matrix, raw aperture and `GetBakeVolumes`).
  The raw aperture is measured per instance through world matrices (ulps differ by pose); leaf
  slabs come from the prefab's first measurement (`navGateCacheByPrefab`). `build/doors.rs`
  (`RefreshNavAperture`, `TryGetNavDoorwayBakeVolume`, `BuildDoorVolume`, `BuildBakeVolumes`) is
  bit-exact on all world gate doors (`bake_volumes_match_vanilla`, ignored).
- Collect (`navbuild/gates.rs`, from `<truth>/doornav.<size>.<seed>.json`): a gate door's moving colliders
  (matched to library parts by door-local shape centre) and every collider of an NPC-openable
  non-gate door are not sources; gate doors join the tile's set from the overlap, then
  `CollectGateDoorsReaching` (32 m `doorGrid` cells, reach +6, write bounds); their
  `GetBakeVolumes` (all leaves, then all doorways) go to the build. Per-instance raw apertures
  come from the dump's world doors (by position), else the prefab's.
- Area 62 (`navbuild/modvol.rs`, from `<truth>/modvol.<size>.<seed>.json`, tools/truth `ModVolDump`): colliders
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
the same `BackgroundTileBuilder` pipeline. Data: `<truth>/indnav.<size>.<seed>.json` (tools/truth `IndNavDump`:
live transforms, `size`, `canMove`/`forceHiRes`/`buildOnEnable`, owning entity, built tiles with
data when the dump runs after the build); registry `navbuild/indnav.rs`. A map without that file has its rigs and labs worked out from
its records and colliders (`navbuild/indscene.rs`, sizes from any map's `indnav.json`). A mine dungeon's registers with its cells, fresh or loaded
(`navbuild/runtime.rs::dungeon`); TODO: the Xmas dungeon and the bunkers, whose sizes no dump holds.
`RustNavigation.RebuildTilesInBounds` rebuilds the independents in bounds first (moving ones
refuse), then the default; their `AddTile` → `RustNavDoorGates.OnTileBuilt` queues doors in the
tile's region (10 m) for `FlushTileReasserts`, which writes to the default and to the independent
navmesh the door stands in (`doorapply.rs`, as every door toggle does), and `Rebuild` ends with
`ReassertInBounds(bounds)`. npcw7's lab/rig door writes (all 0 polys on the default) come from
these. Ours (`queue.rs`): `TileBuilder` holds the registry; boot `Rebuild` queues every
independent tile row by row at `navbuild::start`, requests route independents first, builds use
the navmesh's grid and `ForceHiRes`, and a built tile only feeds `OnTileBuilt` (its grid).
`ReassertInBounds` runs unchecked for tiles landed before the det start save. That save gates
only the default navmesh's landings (`rsf.navtiles.gate`); independents land through it.
Boot timing pin: vanilla lands its still-pending boot tiles over det ticks 1–10 (wall-clock
`addTileBudgetMs`/`collectBudgetMs` and worker latency, unseedable). The `navtiles` bin keeps the
independents' AddTile/FailTile frames (no data) in navtiles.jsonl; with a gate, `boot_pinned`
queues only the tiles landed before it, each due at vanilla's frame (others landed before the
save). Without the records, every tile queues and lands on the first tick; a live server's workers build them.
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

Animals, herd and NPCs walk one native navmesh (`navbuild/shared.rs`); replays and det runs keep a copy each (`+rsf.navmesh.own 1`).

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
  After both queues and the swimmers, one pass ticks every enabled agent (`brain/agents.rs`,
  `RustNavMeshAgent.TickEnabledComponents`), from its own list's end: enable order, a removal
  moves the last one into the hole. A sleeping animal keeps its agent there, a sleeping scientist
  doesn't. So no FSM sees another's move of the same frame.
  Brains read vanilla's `Time.time` (`clocks::vanilla::time`, docs/net/replay/STATEDIFF.md § Watch) and make one
  pass per vanilla instant.
- Random: every draw goes through `rand` sites (`Type.Method`, own stream, pins, draw log); the
  host borrows the draw resources (`rand::lend`).
- Navmeshes: `out/nav/proceduralmap.1000.12345.289.navmesh`, `…2000.2026.289.navmesh`
  (`tools/map-sav.sh`).

Pin drop: regress entries with `live_animals = true` run `+rsf.ai.live 1`; only captures with
`gen2_state` records may carry it (docs/net/replay/REGRESS.md § Regression set). Old captures
mostly gain `destroy/spawn <animal>(other)` diffs: ours roams elsewhere than vanilla's animal.

### Scientist2 (`npc/sci2/`, `+rsf.npc.live 1`)

Every `ScientistNPC2` (oil rig spawners; puzzle reset respawn) gets a `Sci2Brain` at its first frame:
Scientist2FSM graph, agent bound where it stands (`Navs::bind_at`: the rig's static independent
navmesh), prefab agent values in `sci2::agent_params` (capture deepsea-npc32). Per frame, at its turn
in the animals' `defaultWorkQueue` (`animal/brain/queue.rs`: spawn order, a kill swap-removes, a wake
rejoins at the tail), before the Gen1 brains (`AIThinkManager`): senses, FSM, `NPCNetworking`; its
agent in the agent pass (§ Work queues above); DetClock runs every queued FSM, lockstep's clock.
The host owns the world for the tick (`std::mem::take`) and the bound navmesh (moved out of
`NpcAi`). A patrol point must lie in the `NpcZone` that held the scientist at its spawn (`sci2/zones.rs`,
truth npczones.json: the oil rigs' floors), and after each move it opens the NPC doors within 3 m
(`sci2/doors.rs`). Not wired: an opened door's poly flags on a rig's independent navmesh
(`navbuild/doorflags.rs` writes the default one only, so the path isn't replanned), ghost ships' own `NpcZone`s, moving nav spaces (ghost ships).
Fight (`sci2/tick.rs`): after the whole `ServerMgr.Update`, `NpcShootingComponent.Update` of each guard
(FSM list order) fires its gun (`sci2/gun.rs` → `guns/server_use.rs`). Serialized values: gen2.json `senses` and
`fsm.surprised`, npcshooting.json (`sci2/fields.rs`). A new target first surprises a guard: it turns at its agent's
120°/s (a heavy waits 0.5 s, then 45°/s), firing at the earliest after 0.6 s; then DogFight, where its body snaps to
the eyes' direction. From DogFight it runs for cover (GoHide, `scientist/hide.rs`): 16 navmesh spots 4-8 m around it,
walls first, the first one its target can't see; else a free cover point of its `AIInformationZone`
(`sci2/cover.rs`, claims shared with the Gen1 brains); in the open it fails and fights on. In cover it crouches
facing its target's way (StayInCover, `scientist/stay.rs`), and walks out to a spot it can shoot from after 5-10 s,
another one than last time (PopOut, `scientist/peek.rs`). A target out of sight that it has just shot down to half health, or that carries no real
weapon, it rushes (`scientist/rush.rs`), sending the nearest ally that has a target along (`sci2/push.rs`); a target
standing in water it doesn't. Where the target isn't there either it searches
(`scientist/search.rs`), crouched: once on past that place the way it faces, then from spot to spot away from where the
other scientists head; its allies after the same target join in. Back out of cover with nobody to see, it sneaks to a
spot 15 m beside the target, by another way than the straight one (Flank, `scientist/flank.rs`), and waits there: as in
vanilla its speed is 0 from then on, so seeing or forgetting the target or a grenade ends that. At a target that stays
out of sight where it was (2 s, 6 to 50 m off) it throws smoke and rushes in, once a minute for it and the allies it
knows (ThrowGrenade, `scientist/grenade.rs`). Within 4 m of lit smoke nobody's sight line passes (`brain/sight.rs`).
A noise (`sense/detect.rs`) tells a guard where its maker is thought to be: a guard without a target turns there, one that
searches runs there (Chase), or hides when that place is over 50 m off or outside its zone.
All that is the plain scientist's graph. The shotgun's (`scientist/graph/shotgun.rs`) comes out of cover at its target,
fights within 7 m, and throws nothing. The heavy's (`graph/heavy.rs`) knows no cover: it walks at its target shooting,
also at where it should be by now, and stands and shoots within 8 m. Its backpack (`sci2/backpack.rs`) takes 110 damage
of the hits on it, then kills it with an F1. Nobody sends those two along on a rush or a search. Barks are
silent, as vanilla's with `ai.npcbarksenabled` at its default; switching that on does nothing here.
Tests: `npc_sci2_fight.rs`, `npc_sci2_hide.rs`, `npc_sci2_rush.rs`, `npc_sci2_search.rs`, `npc_sci2_flank.rs`,
`npc_sci2_hearing.rs`, `npc_sci2_grenade.rs`, `npc_sci2_heavy.rs`
(`RUST_LOG=rsf_server::npc=debug` prints the states); rsf-ai `scientist_hide.rs`, `scientist_rush.rs`,
`scientist_search.rs`, `scientist_flank.rs`, `scientist_grenade.rs`, `scientist_gun.rs`: the spots, their order, the draws,
the facing in cover, the ally sent along, the ways round, the throws and each shot's miss, spread, ray and burst against a vanilla fight
(data/vectors/server/sci2-hide).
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
  ticks inside `rand::with_scope(uid)`, so cross-animal tick order does not reorder draws. Tick
  order itself is vanilla's work queues (`brain/queue.rs`): it matters where one brain reads
  another's pose mid-frame (a chase).
- Restore (`brain/restore.rs`): an animal's last entry before the start save is re-entered from
  its pose with its `s0` (`Host::forced`), roam `home` and senses target (`mark_target`: the
  target at the mark, captures since fix-gen2fsm3; else the entry's `other`), FSM clock at
  the entry, and the senses' tick phase (`sense`: `nextRefreshTime`, `LastTickTime`, written by
  HerdTap's re-write at each `rsf.mark`, captures since fix-ai8); a moving agent then walks
  vanilla's recorded frames up to the save (without frames: jumps to the current pose and
  re-paths, `Agent::relocate`). The FSM's next refresh follows vanilla's ticks over those frames
  (a forced tick the frame after the entry, then every 0.5 s), else every restored brain shares
  ours' restore phase. A restored `Roam` (basic or predator) from a capture without `home` (before fix-ai6) keeps
  vanilla's recorded `target` (`Agent::retarget`): without home, ours' scoring picks elsewhere.
  An animal first recorded after the save (its state then is unknown)
  waits until that entry and enters it from its own pose.
- Puppets' hidden stretches (`animal::shadow`): a pinned animal no viewer sees yet (no `start`)
  or that left to Limbo follows its `gen2_state` poses, as after its track ends (holding it at
  its first sighting puts it there early).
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
§ Live brains; next: research/npc-handover.md). Ported pieces: docs/server/AI-PORTED.md § Gen1 NPCs.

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
- A roaming scientist may stand in `Roam` for good, in vanilla too (arctic base, 2000/2026: 15 of 69 stay on their spawn
  point). `lastThinkTime` starts at 0, so the first think's delta fires the `Idle` timer at once; the body first ticks 1 s
  later (`MovementTickStartDelay`). An agent at the end of a short path by then has no path left to lead the body, which
  is over `StoppingDistance` from it: `Moving` stays true.
- Undisturbed underwater dwellers stand: 179 of 179 in vanilla's records (windows over 20 s).
Captures: npc8 (zone / path-finder / throw / reload probes carry state; unexercised: zone grids,
`returnRandom`), npc7 (FRAMES=4800, `--cap 3000 --per-shape 40`; skips = the SetDestination
NavigationSpeed overload, checked through its float call, and leaves vanilla never recorded).
Checked in (`data/vectors`): a pick per (design, state, callee-shape) bucket. Truth `npcs.json`
(`tools/truth/src/NpcDump.cs`) → `prefab::parse_all`, `tests/prefabs.rs` (`RSF_NPC_TRUTH`: every
Scientist/Scarecrow prefab has a design that decodes). Next: research/npc-handover.md.
