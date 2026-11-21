# Events handover (fix-events11, events8 agent)

This is the state of the scheduled-events port (research/porting-plan.md system 6).

## Start here (next agent)

1. Bench-entity skips: done in fix-events8 (below).
2. Timer families: hunt, PuzzleRespawn and excavator done (fix-events9/10); turret RC done
   (fix-events11). Re-check the hunt-timers / excavator-timers A/Bs once npc69's
   SendGlobalNetworkUpdate one-shot lands (it reorders the shared invoke handler): `ours-det.sh`
   recipe in § fix-events10, vanilla dirs stay valid.
3. Open, in order:
   - RCEntity pool for CCTV_RC / OrientableLight saves (`entity/msg_pool.rs::pooled_rc_entity`;
     they still write password "" always, CCTV a null identifier off disk; vanilla's pooled
     message resets both to ""). Their network saves feed the pool too.
   - Dump-249 tower ulps: cargo-crane check 12943/12944, a carried container's pos.x 2 ulps
     (`ServerTowerGrab.position` through the crane hierarchy while it turns; § third push below).
   - ch47-reinforce recapture: regenerating ch47-reinforce.toml adds
     `roots = ["BaseMountable.Mounted"]` (§ io16b note below); SpawnPassenger's 8 still skip.
   - The parked Door; transform.hasChanged (npc55) unblocks TrainSignal.ServerInit #0–2 and the
     other ServerInit knowns; cap-cargo-crane#43/#48 container-UID knowns (sentry-target#6231).
   - Net-id boot gap (npc55) behind every A/B id offset. One family per branch, det A/B each (method: § fix-events5/7).

Docs:
- docs/server/EVENTS.md: cargo ship (+ scientists), CH47.
- docs/server/BRADLEY.md.
- docs/server/HELI.md.
- docs/physics/PHYSICS.md § Load-time destroys, § Sphere sweeps, § Native oracle, § Pruner order.
- research/physx-pruner.md: Unity's scene-query pruners (BVHPruner for statics), status.

## Done

- Cargo ship (`events/cargo/`) and CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10–16: load-time destroys, capsule scene layer, `scene-diff`, the Bradley, its road,
  static capsules / boxes / terrain sweeps bit-exact, the native PhysX oracle, cargo scientists.
- fix-events17:
  - **Static pruner order** (`rsf-physics world/pruner/`, PHYSICS.md § Pruner order): the live
    BVHPruner dumped from vanilla (`PxPruner.cs`, `task physics:pruner`), leaves matched to our
    statics, walked in vanilla's order (native-checked: `rsf-physics pruner-check`, 0 diffs on
    100k queries per tree). The server loads `pruner.<size>.<seed>.txt` beside the colliders;
    event checks take `RSF_WORLD_PRUNER`. The 5 out/events14/hf terrain probes are exact.
  - **Strafe box**: an unconnected dead player's `Invoke(KillMessage, 0)` runs in LateUpdate
    (`Invoke::KillMessage`); the box dies through GroundWatch next frame. Strafe 672/672.
  - Event checks really load the building data (`Content.building`; it was default before).
- fix-events18:
  - **PlayerGrid** (`entity/player_grid.rs`, `Player.grid_cell`): set at ServerInit (new
    player, sleeper load), moved by `BasePlayer.NetworkPositionTick` (`PositionDirty`, before
    ValidBounds) and `MovePosition` (teleport, mount, ServerFall); RespawnAt leaves it. Voice
    relay and heli targets query it. Vanilla probes (repro-ev18 r1, `grid-probes`:
    `Query.EntityTree.MovePlayer/AddPlayer`, `RespawnAt`, `MovePosition`): `teleportpos` DOES
    move the grid (MovePosition → `NetworkPositionTick()` → `TransformChanged`), so the plugins
    agent's "stale after teleport" was a respawn case; voice repro 0 voice diffs, combat-kill-s3
    keeps 75 with fix-plugins14's voice change (76 without the grid).
  - Lead (not fixed): the heli root has a kinematic Rigidbody (mass 1, no interpolation,
    implicit COM/tensor; `rsf-assets-scan --prefab … --fields N` now prints class 54).
- fix-events19:
  - **Heli gibs as PhysX bodies** (`item_physics::gib`, `Kind::Gib`, PHYSX.md): the gib source's
    renderer meshes baked into worldmodels.bin (`rsf-physics bake --gib-sources "/servergibs_"`,
    in `task physics:worldmodels`; 4 servergibs prefabs, the heli's 10 pieces in heli.json order),
    convex, Discrete, one `CreateGibs` call's pieces in one ignore group (shim filter word0 >> 5),
    the `Vector3Ex.Range` spin applied, a `syncPosition` tick so `ValidBounds` kills them below
    −500. PhysX mode no longer adds sphere bodies' (`ItemBody`: crates, fireballs) colliders as
    statics: the wreck's crate knocked 5812 and held 5807 up. With `--features physx` all four
    vanilla gibs (5807/5812/5814/5815) fall through and die; the heli check is 1947/2072 (all
    125 left are h1's rotation). The physx feature build was broken on fix-events18
    (`TrackPin.parent`); fixed.
- fix-events20:
  - The gate lints `rsf-server --features physx` (`clippy-physx` stage, ~27 s per gate); its 4
    old lints are fixed.
  - **h1 rotation = parenting**: h1 flies through the harbor swing bridge's `TriggerParent`
    (f5550–f5576) and vanilla parents it; while parented, every pose write round-trips through
    the bridge (x/z −0, y/w ulps). Found with `RSF_TAP_HELIROT=1` (tools/tap `HeliRotTap`).
    Ported: `events/heli/parent.rs` (HELI.md § Parenting). Main 1947 → 1955/2072.
  - **Mirrored chains**: Unity's world rotation applies `scaleMulQuat` per level; all 400
    `lossy_scale` oracle rows exact (PHYSICS.md). None of the 12 capsule distance misses is
    mirrored, so they did not move (3,029/3,041).
  - The physx heli check no longer needs `RSF_PX_WORLDMODELS` (absolute colliders path).
- fix-events21:
  - **Dive sites** (HELI.md § Physics): the "missing seabed collider" at f6676 is divesite_d 5136,
    one of 8 dive sites vanilla's `SpawnTick` places at f1932 (not in the save: `DiveSite` is not
    saved). Not a bake gap. `populate::collider_pins` places vanilla's (tap `rsf.dumptype <Type>`
    + `RSF_DET_SPAWNS`) as colliders in the event checks. Main recaptured (out/ev21/heli-main):
    2072/2072 physx. Diag captures out/ev21/heli-p3, heli-p4 (p4: per-frame f6593–6800, 3095/3095).
  - Heli parenting: snapshots carry the local pose + `ParentInfo`; a moved host carries the heli; a
    dying host kills it; `reparent_scale` (Unity's `SetParent` localScale, general 3×3 inverse,
    fitted on h1) gives the 1-ulp localScale.

- fix-events22:
  - **Map-nested entities rerooted** (`rsf-physics library/reroot.rs`, PHYSICS.md § Sphere
    sweeps): `SpawnAsMapEntity` detaches the first `BaseEntity` GameObject below a map placement.
    The bake marks each part's level (`RERT` section; `BaseEntity` = serialized `prefabID` +
    `enableSaving`); map statics place the rest of the chain under the detached root (world pos,
    store-normalised world rot, localScale = old lossy). Capsule distances 3,029 → 3,034/3,041;
    all 7,009 oracle hits: 15 more exact, 1 worse. A staged bake needs its `.bv4` beside it, or
    mesh sweeps fall back to index order. `RSF_WORLD_COLLIDERS` = a staged bake for event checks.
  - Event checks print the fireballs only one side has when the counts differ.

- fix-events23:
  - **Wreck fireballs teleport** (HELI.md § Physics): tap `FireBallTap` (`RSF_TAP_FIREBALL=1`:
    transform per player-loop phase, the first physics queries after a spread child's Spawn).
    Unity resets an interpolated body's transform to its PhysX pose before a frame's fixed
    steps; a child moved off its `CreateEntity` origin keeps the spot only if some physics query
    (autoSyncTransforms on: each syncs) runs before. Vanilla main: all 4 teleports had 0 queries
    before the next step; every stayed one had one (a stationary fireball's `Vis.Entities` later
    in the invoke pass, or the next frame's heli/player casts). Ported: `item_physics::pose_sync`
    (`PhysicsWorld::query_count`; Update-phase window between our fireball tick and
    `run_late_invokes` excluded), fireball invokes in time order, fireballs' `syncPosition`
    tick (`net_position::start_synced`, also the gibs'). Fireball-count dumps 88 → 29 differ.
  - Gotcha: reading any `Rigidbody` property in a tap syncs transforms and hides the bug.

- fix-events24:
  - **Spread generation**: `SetGeneration` does take the float (vanilla's rolls: a grandchild
    fails at 0.83, heli-main f6712); children are parent + 1 (COMBAT.md). Ours had 22 children.
  - **Fixed grid on `Time.time`** (`item_physics::step_fixed`, `pose_sync::frame_start`): the
    "frame late" spread was our clock. Lockstep `SimTime` = vanilla `Time.time` + 0.032; the
    PhysicsClock grid is vanilla's `fixedTime`, so ours stepped a frame early (f6681 instead of
    f6682) and the 5916 teleport never happened. Now `start::time`. Census FireBall misses: 0.
    Fireball-count dumps 29 → 12 differ.
  - Trigger contacts are not queries (`PhysicsWorld::trigger_overlap`, no transform sync): parent
    triggers, hurt triggers, workbench triggers, safe zones. The workbench one synced 5916.
  - **Impact fireballs** (`create_on_impact`): every `createOnImpact` prefab interpolates
    (`rsf-assets-scan --prefab … --fields 600`: `m_Interpolate=1` on fireball_small, _arrow,
    _shotgun, _molotov), so the origin rule applies; `moved_from_origin(.., in_invoke: false)`:
    an RPC spawn counts the Update-phase queries after it (no pause window).
  - **Safe zones** (SERVER.md § Safe zones): `world::safe_zone_trigger` (player membership per
    physics step, `in_safe_zone`), `safe_zones::is_bounds_inside` (BaseNPC2), truth dump extended
    (transform, height limits, collider shape). Wired: heli new targets, Bradley targets.

- fix-events25:
  - **Fireball invokes on the `InvokeHandler`** (lockstep): `FireBall.ServerInit` queues
    `Think`/`Extinguish`/`TryToSpread` (`fireball::rolled`, `run_method`); census `InvokeOrder`
    gives vanilla's list order. The own-timer path (`fireball_timers.rs`) stays for non-lockstep
    and pinned replays. heli-f3 fireball dumps 12 → 2; the 4 teleports land on vanilla's frames.
  - **Fireball drag 0**: every FireBall prefab's Rigidbody has `m_LinearDamping` 0
    (`rsf-assets-scan --prefab`; tap: vx/vz bit-constant per step); ours used DroppedItem's 0.1,
    so fallen ones died late. Fireball dumps 2 → 0 (main and heli-f3).
  - **Safe zones for vehicles**: monument `TriggerSafeZone.interestLayers` = 163840 (Vehicle
    World + Player Server; `rsf-assets-scan --behaviour TriggerSafeZone`); `Vehicle::safe_zones`.
    Wired: sub torpedo (driver `Env::in_safe_zone`), attack heli gunner view + `Reserved10`,
    `BaseHelicopter.OnDied` fireballs. No capture exercises a vehicle in a zone.
  - **Dive sites from the real population** in the heli main check (`populate::init` in its
    install; the divesites population alone gave 1955/2072: the fill's draws are shared).

- fix-events29:
  - **Puzzle reset in windows** (EVENTS.md § Puzzles): `RespawnGroups` scheduled outside lockstep
    (it never ran in windows: no `InvokeHandler`); window group members adopted at the points;
    ported spawns claim vanilla's delayed pin (uid, contents after it); `GetSpawnGroups` in dump
    order (was sorted: barricade/card uids swapped); `SpawnPointInstance.Retire` on death;
    `GenericSpawnPoint.spawnEffect`; a loot refill into an unsaved container forbids held-entity
    saving. Regress `events28-keycard` 0/26.
  - Filtered regress (14 incl. all `frame_grid` entries, halloween, loot/spawn/hack entries): all
    pass, 3 "better".
- fix-events30:
  - **CH47 reinforcements 1552/1552**: not the passengers' brains. Riders were synced to their
    anchors only late in the frame (`vehicle::frame`); vanilla's `BaseMountable.PlayerSyncCycle`
    runs in ServerMgr.Update, before the scenario postfix and LateUpdate's invokes. Now
    `mount::player_sync_cycle` after the fixed-update chain (the late `sync` keeps dismounts). The
    climbing heli showed the one-step lag; ch47a's dumps fell on frames without a fixed step.
  - **Puzzle pre-reset radiation zone** (`spawn_group/puzzle_rad.rs`): the
    `twotierradiationsphere` (truth radiation.json `prefabs`, new in `RadiationDump.cs`) at the
    origin, levels/bypass/height checks, 25 Radiation at full, warning toasts; doses through
    `metabolism::radiation::OwnedZones`. Only one active `radiationReset` puzzle on 1000/12345
    (harbor_2's green card, radius 7). Repro data/repro/puzzle-radiation.txt.
  - `NoPlayersIOReset` exists only on the train caboose prefabs (truth `noPlayersResets`): ours
    has no caboose, so nothing to port here.
- fix-events32:
  - **Deep sea cycle** (EVENTS.md § Deep sea): TriggerSpawnGroups, island nav wait (`LateSpawn`),
    exit portal, billboards, ghost ship crate, open ServerTick, wipe steps, CloseDeepSea; the
    manager's ServerTick from the lockstep start list. SpaceCheckingSpawnPoint bounds check
    (`spawn_group::spawn::space_free`). 33937/33937 (out/ev32/deepsea3) once merged with
    fix-gatherfarm10-pin (its census frame_span fix moved the ore field's draws; 33510 before).
  - `spawn_group::run` moved to `spawn_group/invokes.rs` (mod.rs over 300 lines).
- fix-events33:
  - **Island nav meshes** (EVENTS.md § Deep sea, AI.md § Independent navmeshes): runtime
    `AddNavmesh`/`RemoveNavmesh` (`npc/navbuild/runtime.rs`), islands registered by
    `UpdateNavMeshAndWait`, `buildOnEnable` prefabs (ghost ships, synchronous) at spawn;
    `WaitingForNavMesh` reads `IsBuilt`. Finding: no island NPCs in 26139947; ghost ship
    `ScientistNPC2` (Scientist2FSM) is unported anywhere (NPC line), so no movement check.
    `RSF_DEEPSEA_NAV=1` cycle check 33937/33937.
  - **Puzzle reset key**: every `ResetTick` keys by place on both sides (census skips owner
    inference for `PuzzleReset`); puzzle radiation 197/197.
  - **Cargo restore panic** (vehicles26): a saved cargo ship's ServerInit ran before
    `events::install` loaded CargoData. Data loads split into `events::load_data`, before
    `init_restored`; test `a_saved_cargo_ship_restores` (fails with the old order).
- fix-events26:
  - **heli-f3 wind**: not a port bug. Its census ends at f8100 (capture FRAMES=8100) and the last
    dumps (f8128..f8320) follow it, so vanilla's `UpdateWind` draws there are unknown. World checks
    now compare only dumps up to det-done.json `frames` (`event_world::world_check_cfg`).
  - **Heli main check time**: boot + population init take ~4 s; the rest is per frame (populated
    world ticking, the wreck's PhysX). A snapshot can't skip it: left as is.
  - **FireBall.Think stationary test** ported (`(pos − lastPos) / deltaTime < 0.05`, lastPos from
    zero). Fire regress entries pass; hurt-fire-s33 state≠ 111 → 109. `CanMerge`/`AddLife` stay
    unported: only flame turret and flamethrower fireballs have `canMerge` (none spawned yet).
  - **F15** (`events/f15.rs`, EVENTS.md § F15): `event_f15e`, 438/438 (out/ev26/f15a). Gotcha:
    entities.json has it as `Assets/Scripts/Entity/Misc/F15/F15E.prefab` (search it lowercased);
    don't store a rotation twice (`StoredRotation::new` stores again: 1-ulp x/z).
- fix-events34:
  - **Heli main physx 2072/2366 → 2072/2072**: not the bake. Measured on copies in out/ev34/physB
    (no `.trig`/`.root`) and physD (colliders5.bin.prev): both 2072/2366. PhysX fireballs off:
    2072/2072. Cause: a55ebe60 made wreck fireballs PhysX bodies, and two gibs rested on them;
    vanilla's `OnKilled` `IgnoreCollision`s each flung fireball with every gib. Ported for heli and
    Bradley (`gib::IgnoresGibs`, rsf-physx filter word1; PHYSX.md).
  - **ExcavatorSignalComputer** (`events/excavator_signal.rs`, EVENTS.md § Deep sea): exact on
    out/ev34/deepsea4 (start draws, flags, charge every dump). Gotcha: read lockstep's
    `determinism::start::time`, not `SimTime` (an offset; the charge drifted 1 ulp from dump 128).
    `RequestSupplies` unchecked (no charge reaches 600 in 237 s).
  - Vanilla drift: deepsea4/5 (same tap, identical to each other) lose deepsea3's f3235
    `RustNavMeshAgent.SampleConnectedPositions` draw; island group points differ from the f3300
    dump on (deepsea4 32120/33624, all MetalDetectorSource). deepsea3 stays the default.
- fix-events35:
  - **deepsea4 32120 → 33624/33624** (deepsea3 33937 still): spawn groups' `create` keeps
    CreateEntity's quaternion as `StoredRotation`. The Euler round trip moved a dock dwelling's deck
    by ulps; at |x| ≈ 4800 the drop ray's hit moved 1e-3, the detector sat 1e-5 above the deck,
    every LOS to ground failed and it died. Found with vanilla det-spawns (out/ev35/ds6) vs ours;
    dwelling euler bits matched det-end.sav (`replay statediff a a --show <id>`).
  - **The f3235 drift is the tap's own doing** (EVENTS.md § Deep sea gotcha): ds7 = old tap source
    (worktree /srv/agents/work/rf-ev35-oldtap at 621de8fa) reproduces deepsea3 exactly; ds6 =
    current tap, same install = deepsea4 through f3420; ds8 bisect: the ScenarioDeepSea dump-line
    change alone flips it (not the FogMachine RandTap site). Agent: Boar 7172 (rand.jsonl `ent`),
    hurt f2866, post-hurt sample f3235 vs f3251.
  - **RequestSupplies** checked: out/ev35/supplies1 46850/46905 (data/scenarios/deepsea-supplies.txt,
    `rsf.set`/`rsf.call` hooks in `excavator_signal`); the rest = the close not killing plane + drop.
  - **Seed scan** (`tools/map-scan.sh`, `cargo run -p rsf-map --example monuments -- <map>`, maps in
    out/ev35/mapscan): 3500/12345 has launch_site_1 + excavator_1 (approved fallback); 3500/2026
    and 4000/12345 launch site only; 3000 seeds 12345, 2026, 1, 2, 3, 7, 42, 100 neither
    (out/ev35/mapscan2.log). Scan stopped at handover; 3000 seeds 1337, 2024, 31337, 99999 not
    done (restart: `SERVER_DIR=… OUT=out/ev35/mapscan tools/locked.sh vanilla sh tools/map-scan.sh
    3000.1337 3000.2024 3000.31337 3000.99999`). `tools/map-sav.sh` clamps MIN_SAVES ≥ 2.
  - Pre-existing (same on the unfixed binary): ch47 5427/7393, ch47_reinforce 1117/3592 (first
    diff dump 21 `_aimDirection`); fixed in fix-events36 (truth, not code).
- fix-events36:
  - **ch47 5427 → 6081/6081, ch47_reinforce 1117 → 1552/1552**: data, not code. veh27's ch47.json
    stage (installed 2026-11-18 02:34) was dumped on world 1000/1 (`tools/truth-run.sh` defaults to
    `SEED=1`), so its `landingZones` were another world's: `closest_landing_zone` returned a far
    zone, no aim override. out/ev36/stage/ch47.json = installed + events9's landingZones (nothing
    else differed); main installed it (old kept as ch47.json.veh27).
  - **Deep sea close (supplies1 46850/46905 → 46850/46850)**: `GetAllDeepSeaEntities` adds the
    global and limbo groups' members before the grid cells; ours swept everything by net id, so the
    plane and drop (global broadcast, high ids) died ~900 frames late (`deep_sea_close.rs`).
  - **Merge fix-events35m (5d636530)**: vehicles29's gib names + debris fire merged with
    events35's gib ignore groups.
  - **Launch site `BradleySpawner`** (`bradley/spawner.rs`, BRADLEY.md § Launch site): truth
    BradleyDump `launchSite` (new), `RuntimePath` gains speed zones and `base` (BasePath rand
    site), `drive.rs` speed-zone cap, scientists' `RoadSpawned` off. Capture out/ev36/launch1
    (data/scenarios/launch-site.txt; its kill steps found no Bradley: vanilla's `Start` is at the
    start frame, the spawn at f96). `launch_site_matches_vanilla` 0/242: everything but the hull's
    `pos.y` matches at dump 2 (fixed: SimTime → `start::time`, spawner in the late-invoke slot,
    `interest=` empty for a BasePath); first diff = body physics `pos.y` (−3e-2). Each run ~25 min
    (3500 world load); run with `RSF_WORLD_M2=out/w3500-12345/m2/proceduralmap.3500.12345.289
    RSF_WORLD_TRUTH=…/truth RSF_WORLD_COLLIDERS=…/physics/colliders5.bin
    RSF_WORLD_PLACEMENT=…/building/placement.json RSF_WORLD_PRUNER=<missing file>`.
  - **Seed scan done**: 3000 seeds 1337, 2024, 31337, 99999 have neither monument
    (out/ev35/mapscan3.log). World = 3500/12345 (approved).
  - **Heli main physx 2072/2073** (HelicopterDebris#1 at dump 105, y −494, ours one dump longer)
    on fix-events36 before and after the vehicles29 merge: not the merge. Not diagnosed. No
    shared truth/physics file changed after fix-events34's 2072/2072 except ch47.json,
    deepsea.json and out/building extra.json.
- fix-events37:
  - **Merges**: origin/fix-vehicles32-pin (4116434c; airdrop 67/67, bradley_road 880/880
    unchanged), then origin/master b541fd59.
  - **Launch site 0/242 → 370/738 (Bradley exact over 124 dumps)**: pins loaded all along; ours
    read LateUpdate records one ahead. A Bradley spawned in the LateUpdate slot gets its first
    `LateUpdate` the next frame (probe wall-time gaps + det.jsonl `ft`: steps on even frames), so
    record 0 is that frame's (`pins.rs` cursor). Spawner dues now f32 + DoTick reschedule (no
    measured change). Recaptured as out/ev37/launch2 (new tap, `RSF_DET_INVOKES`). Left: excavator
    piles' rotation, AIZ `PuzzleReset` 5245 (BRADLEY.md § Launch site).
  - **Excavator** (`deployable/excavator/`, EVENTS.md § Excavator): DieselEngine + ExcavatorArm
    port, truth entities.json fields, tap/ours dump tokens, data/scenarios/excavator.txt,
    data/vector-probes/excavator.toml. Capture out/ev37/exc1: 148/366, engine and arm exact; left
    = piles' restored rotation (1 ulp y/w: ours `Quaternion.Euler` of the saved angles; the
    engine's matches) and the PuzzleReset line.
  - Short-run trick: a capture dir of symlinks with a truncated server.log (out/ev37/launch-short)
    runs the 25 min w3500 check in ~1 min (frames = the log's last step).
- fix-events38 (base 27008645; ungated push):
  - **Deep sea close (main's priority)**: 9e2ecafd's global/limbo-first order put the ghost ships'
    sleeping (limbo) scientists early; vanilla's `NPCSpawner.attachToParent` parents them to the
    ship (skipParented, they die with it, no yield). Ported as a kill link only (`SpawnedBy`,
    `spawn_group::Live::attach`, NPCSpawner + `GhostShip:` only; TODO the parent-local frame).
    NAV cycle (`RSF_DEEPSEA_NAV=1 RSF_NPC_TRUTH=out/truth/26139947/npcs.json`) 33937/33937;
    non-NAV cycle 33936/33937 and supplies1 46849/46850 (DeepSeaManager row one dump early: ours
    without nav still spawns ghost NPCs that now die with the ship); sci2 ≤1 cm 64683 (main's
    target 64839, not reached; not bisected against the w3500 commit below).
    Evidence: vanilla's DeepSeaGroup (vis group 3) is transient (deepsea3 tap GroupChange: all
    515 members go g3 → layer-5 cell at the opening), so "DeepSeaGroup first" changes nothing.
    Negative: attaching JunkPileWaterSpawner's loot too (vanilla parents it as well) ends the
    close 3 dumps early (33934/33937, 46847/46850): something else in ours' yields differs.
  - **w3500 (goals 1, 2)**: launch short check (out/ev38/launch-short, f292) 48/48 (was 25/48).
    (a) PuzzleReset 5245: the launch/excavator checks never ran the start list
    (`check_start_list` now, as puzzle_radiation); an AIZ reset gets no sphere zone (vanilla's
    `GetAIZone` is null on w3500: no AIZ registered); the box branch is a TODO. (b) piles'
    rotation: a save record's root holds `store(Euler(rot))` (`RestoredEuler`,
    `bounds::transform_rotation`); colliders/prevent/skin take `instantiate_rotation` (the library
    stores itself; a second store is not idempotent, 1.4% of Euler outputs). Python check:
    libm Euler + store matches vanilla's pile, engine and arm bits.
    Full launch/excavator checks, the 1000/12345 checks and regress NOT re-run on it.
  - Excavator payouts (goal 3): data/scenarios/excavator-piles.txt (`rsf.call arm Init` at f8;
    ours' scenario hook added), not captured. Goal 4 untouched.
- fix-events39 (base fix-events38 109ee52d; ungated push):
  - **attachToParent ported for real**: every `attachToParent` group (NPCSpawner and
    JunkPileWaterSpawner; ghost ships, dive sites, water junk piles) `SetParent`s its spawn with
    worldPositionStays (`children::parenting::set_parent`: Parented + local pose, parent's group,
    snapshot parent/local). `set_parent` reads `StoredRotation`; NPC moves on a parent keep the
    local pose (`parenting::set_world_pose`: sci2 `place`, brain `move_body`), EntityPosition of a
    parented non-player = local pose + parent id. Ghost ship crate: `SetParent` (it outlived the
    ship and cost a pass-1 yield).
  - **ValidBounds**: `IsInsideDeepSea` is inside (vanilla's first test). Ours killed every
    deep-sea backpack, and the boat crews (`OnInvalidPosition`) long before the close.
  - Vanilla kill list: out/ev39/ds39 (current tap, `RSF_DET_SPAWNS=7600`, same scenario; ours on it
    `RSF_DEEPSEA_CYCLE=out/ev39/ds39/server.log`). Its yields per root kind vs ours (NAV) differ only
    in: item_drop_backpack 50/0, item_drop_buoyant 12/0, scientist2 35/25, scientist_corpse 50/0,
    oil_barrel 6/3, sulfur-ore 3/0, crate_cannons 2/0, rowboat 2/0, elevator lift 1/0. Chain:
    a boat's Kill → `DismountAllPlayers` → no dismount point at sea → `Hurt(1000)` → corpse
    (pass 1 yields) → its `DropItems` backpack (pass 2 yields); boats' storage `DropItems`
    (`item_drop_buoyant`). Ours: the crews survive the boat (dismount finds a point) and are
    never killed (alive after pass 3: check `kill_list`'s player branch for them). Scientist2:
    vanilla's 35 are `NPCSpawner.LateSpawn` (f4466–4607), ours 25.
  - Scores (deepsea3): cycle 33932/33937, NAV 33933/33937, supplies1 46845/46850 (all: the
    DeepSeaManager row ends early; before: 33936/33937/46849 by cancelling errors). sci2 ≤1 cm
    64781 (exact 37008; was 64683/36775). On ds39: NAV 33620/33624.
  - Negative: before this the non-NAV check could only match by accident: vanilla's 35 LateSpawn
    scientists need nav (ours spawns none without `RSF_DEEPSEA_NAV`).
  - sci2 ≤1 cm bisect (NAV cycle): 27008645 64715, 9da3553a (kill link) 64683, 42a41f5a (w3500)
    64683: the w3500 commit moves nothing. 64839 (fix-npc36) is not reached on this line's base
    either: it comes from code not on it.
  - Re-runs on 56705d5d: launch 738/738 (out/ev39/g1-launch_site.log; was 370/738), excavator
    366/366 (was 148/366), airdrop 67/67, bradley 2065/2065, bradley_road 880/880, doors
    442/18/0/153 (npcw sci2 exact 23670). Regress (10 restore-heavy: vehicles3-deepsea,
    parent-balloon, siege-anchor-s12, physics-corpse-settle, drops-backpack-s21,
    itemphys-poses-s40, world-paint, inv3-corpseuids-s8, worlditem-spoil, combat4-hurtparent-s16):
    10 pass, 9 better (not `--update`d). Clippy set clean, porttags lint clean.
  - Next: the boat crews' death at the close (above), then NPC LateSpawn count; goal 4 untouched.
- fix-events40 (base fix-events39 27d1de78, master 418f42e4 + aa6a7bd2 merged; ungated push):
  - **ServerRHIBS**: `RegisterRHIBs` (`deep_sea_open::ServerRhibs`); `GetAllDeepSeaEntities` kills
    the boats after islands, ghost ships, cities; cleared at each pass end.
  - **Boat crews**: `BoatAI.KillAllRemainingScientists` on the boat's `OnDismountAll`
    (`dismount_all_players` → `boat_ai::kill_all_remaining_scientists`; Die + corpse; it stays
    subscribed after `RemoveAI`; TODO `BoatDied`). Riders of Parent/ParentAIOnly seats
    (`mountSyncType`, `vehicle::mount::parent_seat`) count as parented in the kill list (ours
    keeps riders unparented). ds39: corpses 50/50, backpacks 50/50.
  - **Boat storage**: `MotorRowboat.DoServerDestroy` drops `storageUnitInstance`
    (`vehicle::loot::drop_storage_unit`); `StorageContainer.DropItems` honours `dropFloats`
    (`item_drop_buoyant`, `loot::drop_items`); a parented storage's drop point/rotation is world
    space. ds39 buoyant 12/12.
  - **Spawn-group roots with own children** (a dock's rowboat): `children::spawn_for_group`
    spawns them all (was: none); boat groups lost their explicit `spawn_for`.
  - Scores (deepsea3, after both merges): cycle 33936/33937, NAV 33936/33937, supplies1
    46849/46850, sci2 ≤1 cm 64819 (exact 59388; master's navmesh work). ds39 NAV 33623/33624.
    Remaining diff: dump 195, vanilla's manager still Busy: pass 1 yields 813 vs 833.
  - Pass-1 gap (ds39 root kinds): scientist2 25/35, rowboat 0/2, oil_barrel 3/6, sulfur-ore 0/3,
    crate_cannons 0/2, elevator lift 0/1. Measured causes:
    - LateSpawn scientists: ruins_b/c/d NPCSpawners (2 each in vanilla) spawn none — island
      navmesh (ind 9 for ruins_d) is built, the dwelling's 118 colliders are tile sources at
      registration, yet `SamplePosition(2 m)` misses at vanilla's spawn points (-7026,~3,423),
      (-7034,~2,429). An island tile build/sample issue (NPC navbuild owner).
    - Rowboats: vanilla's `SpawnGroup.Clear` retires a spawn moved beyond
      `setFreeIfMovedBeyond` (drifted dock rowboats die later as roots); truth dumps the box as
      null for all groups and ours' rowboats don't drift. Needs the dumper + boat bodies.
    - oil_barrel/ore/cannon crates/lift: not investigated.
  - Holds (pre-second-merge binary): launch 738/738, excavator 366/366, airdrop 67/67, bradley
    2065/2065, road 880/880, doors 442/18/0/153; after it: airdrop, bradley, road again equal.
    Clippy set clean, porttags lint clean, targeted lib tests (deep_sea, dismount, loot, drop,
    children, mount) pass. Regress (vehicles3-deepsea, netvis-dismountkill, mount-dpvshallow,
    mount-staletick, deaths3-mountpickup-s33, decay-vehicles-s20, hurt2-helikill-s1,
    deaths2-carrepel-s31, drops-backpack-s21, vehicles2-ramleave): 10 pass, none changed.
  - Merge gotcha: master's `OnContainerDropItems` hook and `dropFloats` share `drop_items`'
    `single` (= LootContainer || (≤1 item && !dropFloats), vanilla's condition).
  - Tooling: out/ev40/ds.sh (ds39 NAV run + ours' det-spawns) and killdiff.py (kill counts per
    prefab vs vanilla's det-spawns).
- fix-events41 (deep sea terrain, layer-5 kill order):
  - **LateSpawn**: ours' island tiles sampled the map heightmap (clamped edge = buried floor).
    Ported `deepSeaHeights` + island blits + `CreateSampler(deepSea)` + the manager's walls and
    y −50 floor cube (`deep_sea_terrain.rs`, EVENTS.md § Deep sea). Embedded palms baked into
    island prefabs were nav sources (vanilla: TreeEntity, skipped; `collect::skipped_embedded`).
    Vanilla capture with tile geo: out/ev41/v1 (vnav.sh, deepsea-boats scenario); island tiles
    3577/4117 byte-identical (5/1154 before), rest ulp-level or ghost-ship door bits
    (door.hinged.nms_grey: ours-only 1–12 tri runs; TODO).
  - **Kill order**: `GetAllDeepSeaEntities` = lists, `DeepSeaGroup`, global/limbo inside, layer-5
    cells; ported with the grid's deep sea layer. ds39 pass-1 gap now only elevator lift 0/1
    (scientist2 35/35, rowboat/oil/ore/cannon crates equal; all 100 goal-3 kills match by spawn).
  - **Rowboats**: truth (staged, FreeBox dumper, reverted) shows `setFreeIfMovedBeyond` null on
    every group incl. the islands', so `SpawnGroup.Clear` kills all; the 2/0 gap was kill order.
    Vanilla boats drift 0.8–2.5 m after spawn (PhysX buoyancy, not ported; harmless here).
  - Open: `TerrainHeightMap.GetHeight` in the deep sea (30 `world::height` callers sample the map;
    metal_detector_source_deepsea lands y 1.6 vs 6.1); `BoatBuildingStation.ServerInit` static
    y = water surface + 0.57 (ours keeps prefab y −12.9/−512.9); elevator lift kill.
  - Scores: cycle 33936/33937, NAV 33937/33937, supplies1 46849/46850, sci2 ≤1 cm 73500
    (exact 68668), ds39 NAV 33624/33624; npcw1 navtiles 426/53/0, doors 442/18/0/153, world
    check 387 npcs (pos_1m 375). out/ev41/scores.sh, ds.sh.
- fix-events42 (base fix-events41 e1a26c04; ungated push; tools out/ev42: build.sh, scores.sh,
  ds.sh, poscmp.py, geocmp.py, dwr.py, geo.sh):
  - **GetHeight/GetNormal in the deep sea**: `deepSeaHeights` lives in `world::HeightMap` and
    rsf-physics `Terrain` (one writer, `deep_sea_terrain::publish`; frame and floor in
    `rsf_physics::terrain::deep_sea`); `TerrainWaterMap.GetHeight` there = −50. Caller audit: all
    `GetHeight(Vector3)` sites now route; socket_mod/AntiHack mesh checks use the map mesh as
    vanilla. `BaseSpawnPoint.DropToGround`'s terrain clamp ported. ds39 metal detector sources
    104/104 ≤1 cm (101 before; the 6.1 vs 1.6 one was the clamp).
  - **BoatBuildingStation.ServerInit** (`deployable/boat_station.rs`, truth `IsStatic`): 6/6 ≤1 cm.
  - **Elevator lift**: truth ChildrenDump read `diesWithRoot` after killing earlier survivors (an
    elevator's kill takes its lift). Fixed dumper; staged out/truth-stage/events42/children.json =
    installed + the new dump's loose `diesWithRoot` (33 flips: 3 lifts, 30 vending markers;
    `dwr.py`). ds39 lift killed as a root in KillAll (f5677 vs vanilla 5694), killdiff row gone.
  - **Vending markers**: the 30 flips exposed ours' template markers (city children; vanilla's
    city spawn makes none). Ported `IsInUnopenedDeepSea` (was never set), `RefreshDeepSeaMapMarkers`
    on the manager's Open change, and template markers hidden in the unopened deep sea.
  - Scores: see the sha's message (deepsea3 / NAV / supplies1 / sci2); ds39 NAV 33624/33624.
  - Not done / Next:
    - Ghost-ship door bits: ours spawns none of a ghost ship's nested entities (truth children
      `rootGone`: JunkPileWater on land kills itself in Spawn). Fix: dump JunkPileWater at
      (−5900, 0, 0), adopt those roots (`dwr.py` does), then drop the root's baked copies of all
      embedded children in `navbuild::collect` (tried, reverted unmeasured). geocmp baseline:
      3577/4117 identical, 420 pairs with ours-only tris (doors, ~10 m boxes).
    - Vending markers: vanilla spawns its 10 at the open (f4463); check ours' frame now.
    - npcw1 world check and filtered regress were not rerun (DropToGround clamp touches every
      spawn-group drop): run `tools/npc-world.sh` and ≤10 NPC/deep-sea regress entries first.
    - Merge with origin/master (children/spawn.rs: one spawns_own implementation, keep workcart
      ids and rowboat children). Done in fix-events43.
- fix-events43 (base fix-events42 0dc7e067 + origin/master d866cd88; tools out/ev43: build.sh,
  check.sh, scores.sh, ds.sh, goal2.sh, kbis.sh; overlay out/ev43/truth = shared + events41/42 staged):
  - **Merge**: `children::spawns_own` (vehicles35) is the one predicate; `spawn_for_group` spawns
    such roots' children through `spawn_for` (ServerInit time); spawn_group's extra call dropped.
  - Scores (scratch = same tree minus master's tooling): deepsea3 33936/33937, NAV 33937/33937,
    supplies1 46849/46850, sci2 exact 68671 / ≤1 cm 73523, ds39 NAV 33624/33624; launch 738/738,
    excavator 366/366, airdrop 67/67, bradley 2065/2065, road 880/880; navtiles 429/50/0, doors
    442/18/0/153; npcw1 387/387/382, Scarecrow 16590/16590. Filtered regress 10/10 PASS.
  - ds39 kill total ours 1899 (vanilla 1972) at fix-events42 itself (out/ev43/kbis.sh); the 1908
    in out/ev42/ours-g2 was an earlier events42 build, not a merge effect.
  - Next: the ghost-ship door bits (fix-events42 § Not done), vending marker frame.
- fix-events1 (events1 agent; worktree rf-ev36m, clone rust-builds/26139947-events1 port 29780,
  tap bin out/tap-bin/events1, scratch out/ev1/):
  - **Live NPC sentries** on the autoturret brain (TURRETS.md § Live sentries); replays keep
    clocks::sentry. New scenario data/scenarios/sentry-target.txt: 32/32 over 7 dumps, io 2/2.
    Player turret checks unchanged: turrets 6/6, turret-gun 2/2, turret-target 67/67,
    turret-weapons 48/48. `entity::sleep_time` = BasePlayer.secondsSleeping.
  - **CargoShip.Load** (`cargo/save.rs`; a restored ship used to re-roll its layout and lose
    dockCount/lifetime/loot rounds) and **CargoPlane.Save/Load** (no cargoPlane on disk before;
    Initialize re-rolls the path, keeps drop/progress). Test `a_saved_cargo_ship_restores` covers both.
  - Tags + vectors for the turret/event accessors (commit message lists them; 18 accepted
    Vector-Skips: MonoBehaviour/plain-class `this`, A* nodes). Tap binds nested probe types.
  - Vector setter gaps left (skips, not fails): ServerInit_Interference (`Vis.colCount` static:
    add to exclude.txt and recapture), Scan RunJob (`authDirty`), Tick RunJob/RunScheduledTick
    (`AttachedWeapon`, `aimCone`), ObjectVisible (`sightRange`), IsEntityHostile
    (`unHostileTime`), SpawnPassenger (`allowedGestures`), SetTarget/TargetScan/TargetTick/FireGun
    (Brain taken out: hand invokers needed). known.txt: 9 with reasons; the map sentry 1036's
    container UID 0 in vanilla's live save is unexplained.
  - Filtered regress 10/10 PASS (turret ×2, heli ×3, deepsea, halloween, woundsave, netvis,
    staletick).
  - Second push: LootContainer.GenerateScrap (9/10 vectors; 1 known: bench uid reuse),
    SupplyDrop.RemoveParachute (4/4), BradleyAPC.Initialize (1/1; destinations now zero until it
    runs), CargoShip.CalculateHarborApproachNodes (computed over the physics scene, asserted equal
    to the dump in `a_saved_cargo_ship_restores`), DeepSeaManager.IsInsideDeepSea(entity), and
    KillAllEntitiesAsync's real-player branch (1000 Radiation, `CLIENT_ClearDeepSeaShoreData`).
    Server vectors 99 pass / 15 known (local binary, cwd = worktree root).
  - Third push: **harbor cranes** (`events/cargo/crane/`: HarborCraneContainerPickup state machine,
    CargoShipContainer; StartHarborApproach replenish + ClearAllHarborEntitiesOnShip,
    OnArrivedAtHarbor's AssignDestination loop). Data = truth `cranes.json` (tools/truth
    `CraneDump.cs`, staged at out/truth-stage/events1/cranes.json); a crane it doesn't list stays
    inert (old behaviour). Capture out/ev1/cap-cargo-crane (data/scenarios/cargo-crane.txt, 21000
    frames), case `cargo_crane_matches_vanilla`: 12943/12944. The one left: a carried container's
    pos.x 2 ulps at dump 249 (`ServerTowerGrab.position` through the crane's hierarchy while it
    turns). Gotcha fixed: line 372's `transform.position =` on a just-parented container keeps
    its local rotation (`parenting::set_world_position`); re-deriving it from the world rotation
    cost 502 ulp diffs. Event checks drop types older captures predate (`NEWER_TYPES`); dump
    tokens `toParent`/`parent` compare as labels. cargo (events8/cargo1) stays 19128/19128 with
    cranes.json installed.
  - Fourth push:
    - **Heli bench H1**: Load sets spotlightTarget, group 2 (globalNetworkBehavior MainIsland),
      a restored tiltRot is kept as the rotor pivot it was saved from. UpdateLastPosition is
      called by the AI's Update (frame.rs), not inside UpdateAnimation. What remains in
      known.txt is labelled H3/H6/H7/H8 (H7: 1-ulp rotation, open).
    - **Tap graph**: ProbeState follows `IEntityRef` (EntityRef<T>), ProbeValue walks a boxed
      Nullable (`moveInProcess`). Crane vectors now carry the target container and the ship.
      Recaptured (55 vectors).
    - Crane rotation is read from the transform (no `Crane.rot` copy that a bench's held
      rotation left stale).
    - **CargoShipContainer.ShouldInheritNetworkGroup** = false: SetParent onto the ship takes the
      grid cell, not the ship's group (`regroup::inherits_network_group`, used by set_parent).
    - Generic watch Fields `creationFrame`, `parentBone` (watch/entity.rs).
    - Crane vectors: 30 known as cap-cargoship#123 (the bench's ServerInit re-seats the ship at
      y -0.346; vanilla's live hull sits at -0.0836 with tilt). The rest skip: maxTargetHeight /
      containerDestinations / enableSaving setters, the `destination` arg, the
      AssignDestination invoker, UpdateArm not ported, a held MedicalTool's parentBone (held
      entities aren't Parented).
  - Fifth push:
    - **Ship re-seat (bench)**: a ship restored from a live snapshot (`SpawnPins::live_save`)
      keeps its hull pose. ServerInit's water-line seat is only for real loads. The bench holds
      recorded rotations before ServerInit (`spawn_records`' `before_init`), so the crane's and
      the ship's cached rotations are vanilla's. All 31 ship-reseat known entries are gone.
    - **UpdateArm / HarborCrane.UpdateArmSupports** ported (`crane/tower.rs`): ArmRoot pitch from
      CraneGrab (`ServerTowerGrab.position + grabOffset`, the scene hook before the first move),
      the supports' LookRotation. Chains come from cranes.json (`$base` names).
    - CargoShipContainer.ShouldInheritNetworkGroup is its own port. BaseEntity's dispatches to it.
      Both are captured (cargo-crane).
    - The `transform.rotation` Field reads a SetParent child's world pose. Template/slot children
      (seats on bones, a container's Door) aren't posed in Unity's frame: 3 Door vectors are known.
  - H7 (22 heli vectors, 1-ulp rotation) was the same cause: the heli cached the save's Euler
    rotation before the bench held vanilla's quaternion. Fixed by `before_init`; removed from known.txt.
  - Template children's world pose (the 3 Door known vectors): tried and reverted (88e27cb5,
    747006ff). In the bench a restored child's world rotation = parent world ∘ local,
    with local = `Quaternion.Euler(saved angles)` or the children.json template's exact
    quaternion (nearest def by local position; exact-position match misses the doors). Either way
    the Door stays 1–2 ulps off vanilla. The same Field also mis-models vehicle seats/modules
    (1 ulp, q vs −q sign flips) and bone-mounted saddles, so it stays SetParent-only. Open: how
    Unity derives a live template child's world rotation.
    Follow-up (offline, f32 over cap-cargo-crane#11625's pre): fold order doesn't matter for
    a root container's 2-level chain. container·template reproduces Door 5147 bit-exact, but
    Door 5148 needs local w 0x3f350500 where children.json has 0x3f350501 (store() keeps it).
    Likely: vanilla spawns the child at parent·template world pose, then SetParent(worldPositionStays)
    re-derives the local (1 ulp). An exact model needs the container's spawn-time rotation;
    parked. Once the container is on the ship, fold the full chain leaf-up (ship, container, door).
  - CH47 OnSpawnedHuman ported (ch47/crew.rs): marker `overrides::IgnoreTutorialPlayers`, read
    into `Senses.p` when the brain attaches (prefab value is always false). Field
    `Brain.Senses.ignoreTutorialPlayers` sits beside it. probes-gen gained `HELD`
    (probes_vectors.rs): a write to a non-entity type an entity reaches by a property path
    (AIBrainSenses → `Brain.Senses`) goes to `state` under that path. ch47-reinforce was
    recaptured: OnSpawnedHuman 2 pass (post false → true). SpawnPassenger's 8 still skip
    (pre `allowedGestures` not settable, as before).
  - BaseAIBrain.SetEnabled ported (npc/brain/overrides.rs): the `BrainDisabled` marker on the NPC
    is the state, mirrored into `Core.disabled` (Think's check) at attach and on each call. Field
    `<Brain>k__BackingField.disabled` (component node). Callers: SpawnInternal for
    `scientistPrefab` (`Passenger` enum, since vanilla compares GameObjectRefs by reference),
    InitiateAnger (on) and UnHostile (off) over mounted ScientistNPCs. Vectors: server/ch47
    (900-frame capture), 2 pass.
  - Static planters' deep-sea mode (farming/static_planter.rs): the 120 s rate, ripe plants, the
    `lastDeepSeaSpawn` wait (`DeepSeaRespawnCheckTimer`, manager Busy), and `OnDeepSeaSpawned` at
    the end of the open (each floating city has 19 planters). Fix: `is_entity_inside_deep_sea` read
    the raw Transform, which is parent-local for a template child. It now uses
    `bounds::world_frame`. Vectors: server/deepsea-cycle (4700-frame capture):
    - OnDeepSeaSpawned: 1 pass, RNG state included (io16b's `roots` = AllStaticPlanters). Pre
      holds the 19 planters; post is capped at 64 nodes.
    - CreateStaticPlants: 8 pass, through planter/growable Fields in farming/watch.rs
      (soilSaturation(Max), stageAge, yieldPool, planter) and randomPerSlot (truth constant). A null
      time cache needs no Field.
    - get_DeepSeaMode: 2 known. They're taken in ServerInit while the planter is still a Unity child
      of the city: the save holds the city-local position and no parent link, and later saves hold
      the world one. No held/roots path reaches a hierarchy-only parent.
    Cycle check 33936/33937 (baseline).
  - io16b (batch 157) merged HELD into `probes_vectors_parts.rs`. Regenerating ch47-reinforce.toml
    now adds `roots = ["BaseMountable.Mounted"]`: recapture it the next time CH47 is touched.
  - Deep sea open/close TODOs:
    - CreateRadVolumes / DestroyRadVolumes (deep_sea_rad.rs): a 250 m LOW slab on every side but
      the exit's, plus the wipe volume over the bounds while `wipe_radiation` is set. All are
      `OwnedZones` of the manager.
    - DoOpenNotification at `PortalEntrance`, the manager's `PortalEntranceTransform`.
      `send_world_notification` now applies the in/out deep-sea split (TODO: IsInTutorial).
    - NetworkTreesScale: the `NetworkEntityScale` marker, so a network save writes `scale`.
    - Fields `__sync_CurrentEntrancePortalDirection` and the `TriggerBase.UseExcludeLayers`
      statics (false; ours has no exclude masks).
    - deepsea-cycle recaptured: the 4 new fns pass (1 each).
  - Next deep sea TODOs:
    - wipe-step toasts
    - the close's shore data, WipeCoordination and fog
    - island map markers
    - the vending IsInsideDeepSea bypass
    - Physics.SetBounds
    - the boats' RegisterRHIBs/LoadMode
  - Then turret RC, the dump-249 tower ulps, the ch47-reinforce recapture and the parked Door.
- fix-events2 (events1 agent, same worktree; branch fast-forwarded from the merged old one):
  - **DeepSeaManager.PostServerLoad** (deep_sea_load.rs), the open branch:
    - It creates the rad volumes and resolves the entrance (falling back to the LootAxisAngle
      direction from `World.Seed`).
    - It activates the entrance, sets the exit to its opposite and spawns the exit portal.
    - RestoreIslandNavMeshes runs as a frame-stepped coroutine (`RestoringNav`).
    - Bug fixed: a loaded open deep sea had no `OpenState`, so its wipe steps and wipe radiation
      never ran. A disk load now starts at index 0, the field default. A live window instead
      takes the steps already reached (`timeLeft` ≥ `TimeToWipe`).
  - Floating cities' and islands' ServerInit fill `Content` (`ServerFloatingCities` /
    `ServerIslands`; a loaded ghost ship is in no list, as in vanilla).
  - `PortalEntrance` is now a resource, set by an open entrance portal (activation, `adopt`).
  - New Fields:
    - ExitPortalDirection, nextWipeStepIndex, PortalDirection
    - `__sync_TimeToWipe`, `__sync_TimeToNextOpening`
    - static RgbEffects.Enabled (a ClientVar)
  - exclude.txt drops the `BaseEntity::saveList` root: it walked the whole map.
  - Vectors:
    - New capture `deepsea-load` boots the cycle's det-end.sav (open). PostServerLoad and
      RestoreIslandNavMeshes pass.
    - DeepSeaFloatingCity.ServerInit still skips: the pre `couldSaveOriginally` is false. It is
      BaseEntity.ServerInit's (`= enableSaving`), which ours runs in `lifecycle::server_init`,
      not in the derived port.
  - **Wipe steps** (deep_sea_wipe.rs): ProcessWipeSteps and OnWipeStepReached.
    - OnWipeStepReached sends the Blue_Long overlay toast to active players inside the deep sea,
      with the minutes left (ceil, at least 1). Then each city's alarm sounds.
    - The phrase tokens come from truth deepsea.json's new `wipeStepTokens` (DeepSeaDump).
      Staged at out/truth-stage/events1/deepsea.json, not installed. Without them, no toast.
    - Deep sea data used to load only at the first open; the manager's ServerInit loads it now.
      Before, a loaded open deep sea had no wipe steps.
    - Tap: a plain-struct arg (all fields simple, Phrase or GameObjectRef) records its fields
      (tools/tap/src/ProbeStruct.cs; args only, state values unchanged). Ours decodes
      `WipeStep`. deepsea-cycle is recaptured to frame 4800, past the steps: 11/11
      DeepSeaManager pass.
- fix-events3:
  - **Prefab `globalBroadcast`** (serialized prefab data, 105 prefabs: deep sea cities/islands/ghost
    ships = DeepSea, ch47/heli/satellite = MainIsland, markers, hackable crates, mortars, supply drops
    = global). ComponentDump writes `globalBroadcast` = `globalNetworkBehavior`. It reads the
    PreProcessed prefab, so trees/bushes (`tree.global_broadcast` off) are not in the set. That matches
    deploy1's bundle scan minus trees/bushes exactly, and its tap check is 19357/19359 (2 misses =
    players in limbo).
    - `PrefabInfo.global_broadcast`. The `Networkable` insert hook adds `GlobalBroadcast`.
      `spawn::create_prefab_with`'s first group is the prefab's global group, not its cell.
    - hackcrate-loot #98 (the crate's late first send) is gone: 43→41 differ. vehicles3-deepsea
      state≠ 344→342.
  - `couldSaveOriginally`: `SaveList.original` (not a component: query order), set after
    load_record. A Field for it; DeepSeaFloatingCity.ServerInit has a custom invoker
    (`deep_sea_load::city_server_init_vector`).
  - ServerInit still skips: room-occlusion statics (`RoomOcclusionManager.PortalStateVersion`,
    `PowergridManager.hasCachedPowerPlantPosition`; same in metal-detector, train-signal).
  - WipeCoordination at the close (resets an existing `Coordination` only; no new resource).
    deepsea-cycle recaptured to frame 7600 (past the close's kills): 1/1.
  - Vending: the NPC model's `bypassDynamicPricing` is also on inside the deep sea.
  - position_tick_vector Fields (ticksSinceStopped, globalBroadcast, transform.hasChanged) read
    for any networkable.
  - Next deep sea TODOs:
    - island and city map markers (deep_sea_spawners.rs)
    - boats' RegisterRHIBs/LoadMode (BoatAI AILoadMode, needs a capture)
    - the entrance portal's DoServerDestroy clear
    - fog, foodTollPaid and Physics.SetBounds: no state in ours
- fix-events4 (base fix-events3 90bfb7b1):
  - Map markers (`deep_sea_markers.rs`): DeepSeaIsland.ServerInit (new) and the city's spawn
    their MapMarker; an island's `_islandType` sync var from its Variant (PackedSyncVar ~33 ms,
    vanilla ~28). children.json marker defs under the roots are skipped (they doubled them).
    Vanilla tap ckpt-hunt-r2: 7 markers, group 0, as ours.
  - BoatAI LoadMode (`spawn_group/boat_ai/load.rs`): GroupId/BoatID/LoadModeSync sync vars
    (16 bytes) set as vanilla's weaver setters; BoatAI.PostServerLoad after DeepSeaManager's:
    LoadAi sets up again, KillAi / KillBoat kill. Probe Fields: `load_fields.rs`.
  - RHIB.AdminKillNoLoot(killMountedNPCs) (`vehicle/loot.rs`): KillBoat (false) and the oil rig
    OnPuzzleReset (true; was a plain Kill that dropped the storage's loot). Vectors: deepsea-load
    (false), new scenario oilrig-boat-reset (true, the rig's second reset).
  - `replay sav near` prints `sync=<hex>`.
  - Open:
    - the islands' type order is shifted by one placement (content order, pre-existing).
    - ServerInit vectors skip on the room-occlusion / powergrid statics: vanilla never calls
      RoomOcclusionManager.Initialize; PortalStateVersion counts Door Open flips (Door.cs:1635).
      Porting it needs a new resource (query order).
    - life-seconds-s2 #106: own-team `client_receiveteaminfo` missing after
      doimmediatedemolish (teams owner).
    - Next: events/ and spawn_group/ `Event(...)` timers onto invoke_lockstep (det A/B per family).
- fix-events5 (base fix-events4 3b4211e6; supply family on invoke_lockstep):
  - `events/lockstep.rs`: Timer → vanilla method/repeat. On the handler: SupplyDrop.MakeLootable,
    SupplyDrop.CheckNightLight (repeating), SupplySignal.FinishUp, SmokeGrenade.FinishUp, and the new
    SmokeGrenade.CheckForWater (InvokeRepeating 1,1; wet = water_factor >= 0.5). Repeats self-re-arm only
    off-handler.
  - Det A/B, scenario supply-timers (vanilla out/ev1/cap-supply-timers): all 9 invoke adds match on
    method and due, in order. Vectors `server/supply-timers`: 9 pass, 2 skip (ServerInit on the
    PowergridManager static).
  - Fix: Explosive.ServerInit kept no flags for a loaded explosive (a lit grenade lost On/Open); EntityFlags
    now seeded from base flags. Prefab constants are held Fields (`explosive/vector_fields.rs`).
  - Open:
    - Net-id gap with own pins (vanilla out/ev1/vsup2, ours out/ev1/sup4, pins out/ev1/pins-vsup2.json):
      2 at boot, 47 at f32. At f32 vanilla has 11 tunnel dwellers and 7 scarecrow_dungeon, ours 8 and 5. Tunnel
      station group 85, DwellingSpawner 57 and minetunnels 96-104 log "wanted" and then never sample. The navmesh
      is ruled out (out/ev1/sup5). Routed to npc55.
    - vehicles47: ours places the tunnel workcarts at boot, vanilla at about 64 s (rf-veh16 train-kill f16).
    - Next: the power-grid / room-occlusion statics, then heli, hunt, PuzzleRespawn/excavator timers.
- fix-events4 follow-up (8378dad7): BoatAI KillBoat links the boat's saved subtree first
  (`children::link_restored_under`; the kill ran before `link_restored`, leaving orphans). statediff
  `roundtrip.rs loaded()` models BoatAI.PostServerLoad's kills.
- fix-events6 (stacked on fix-events5):
  - PowergridManager.GetPowerPlantPosition cached in `IoState.power_plant` (not a new resource type:
    query order), filled at every grid entity's ServerInit (load too); statics settable. io13 owns io/.
  - ServerInit vector entries for the bench's mid-ServerInit saves; the live paths already do these
    (lifecycle::server_init): SmokeGrenade (lastBounceTime = Body::new's now), DeepSeaIsland
    (couldSaveOriginally), ElectricOven (InitializeHealth(startHealth)).
  - Fields: HeldEntity.canBeUsedWithShield (truth base_fields), AnimatedBuildingBlock.Open static.
  - Open:
    - transform.hasChanged not ported (always false): 5 ServerInit vectors known (supply-timers,
      deepsea-cycle known.txt). Server readers: BaseEntity.NetworkPositionTick (BaseEntity.cs:3116),
      WaterVolume.UpdateCachedTransform (WaterVolume.cs:212), MagnetSnap.FixedUpdate (MagnetSnap.cs:18).
      Owner: npc55 (entity/).
    - Rust.Ai.Gen2.Nav.RustNavDoorGates.gatesEnabled static unregistered (BroadcastEntityMessage
      skip): npc55.
    - DeepSeaIsland.ServerInit #58 reads couldSaveOriginally false in some full-run orders (known).
    - TrainSignal: done in fix-events8.
- fix-events8 (stacked on fix-events7): vector bench id collisions.
  - The 11 "net id N is a bench entity" skips were not the same entities: every colliding id held
    another prefab (the bench boots map 1000/12345 procedurally, the capture loads the m2 save), so
    the net id + prefab match the plan proposed never fires. `vector/park.rs` parks whatever bench
    entity holds a pre node's id (NetIndex, group, prefab colliders out, `Disabled`) and puts it
    back after the vector's entities are gone. RSF_VECTORS_SHUFFLE=7 clean.
  - Full run (out/ev8/park3.log): 997 pass / 228 known / 533 skip → 1004 / 232 / 522, 0 fail.
    ShouldInheritNetworkGroup +6 pass, ElevatorStatic.PostServerLoad +1. Known: UpdateFloorPositions
    #12 (as #11: floors found by a physics trace), TrainSignal.ServerInit #0–2 (transform.hasChanged,
    npc55's). TrainSignal.ServerInit got its vector entry (`couldSaveOriginally` first, as DeepSeaIsland).
  - No recapture: the pre nodes build now and the only diff is hasChanged, which a recapture keeps.
- fix-events9 (stacked on fix-events8): hunt timers on invoke_lockstep.
  - EggHuntEvent.StartEvent / DoNetworkUpdate / Cooldown in `events/lockstep.rs`; hunt/mod.rs schedules,
    cancels and tests (`IsInvoking`) through `invoke_lockstep`. Scenario call `IncrementScore <player>`.
  - Det A/B, scenario hunt-timers (vanilla out/ev8/vhunt1, pins out/ev8/pins-vhunt1.json, ours
    out/ev8/hunt1, `ours-hunt.sh` method = fix-events7's): 4/4 adds match method and due (16, 20.75,
    23.875, 206.03125); ids 3576 vs 3574 (boot gap, npc55). The award's "could not find player" warning
    is vanilla's too.
- fix-events10 (stacked on fix-events9): excavator signal timers on the shared table.
  - ExcavatorSignalComputer.ChargeThink (`invoke_repeating`, rearm off-handler) and StopTransmitting
    in `events/lockstep.rs`; the bespoke CHARGE_THINK dispatch in invoke_actions.rs is gone.
  - Det A/B, scenario excavator-timers (deepsea-supplies' opening to RequestSupplies; vanilla
    out/ev8/vexc1, ours out/ev8/exc1, `ours-det.sh`): 4/4 adds match (ChargeThink due 78.46875,
    98.6875, 98.75; StopTransmitting 147.5). Ids 7829/8212/8230 vs 7607/7990/8008 (boot gap).
    vehicles3-deepsea PASS.
  - PuzzleRespawn: already on the handler (`PuzzleReset.RespawnGroups` queue_add on the reset
    sender, ours' timer on the carrier off lockstep); its sender isn't networked, so it stays off the
    Event table. Nothing left there.
  - Net-id gap in the excavator A/B: vanilla 7829/8212/8230, ours 7607/7990/8008 (222 behind, the
    deep sea open's spawns after the boot gap; npc55's). Method/due matched regardless.
  - Ours side of the A/Bs: scratchpad `ev8/ours-det.sh <scenario> <vanilla dir> <name> <grep>`:
    rsf-server +rsf.map/+rsf.save m2, +rsf.pins out/ev8/pins-<vanilla>.json (`replay bootpins`),
    +rsf.lockstep 0.03125, +rsf.detfill <vanilla dir>, +rsf.scenario, RUST_LOG
    rsf_server::invoke=trace; grep "invoke add". Vanilla: determinism-run.sh with
    RSF_DET_INVOKEREG=1 RSF_DET_RANDLOG=1 RSF_DET_SPAWNS=64 RSF_TAP_RAND_SITES=(NPCS.md § Fresh boot
    sites + loot) on SERVER_DIR=26139947-events8, PORT=29560 (clone removed at handover).
- fix-events11 (stacked on fix-events10): turret RC = vanilla's RCEntity pool.
  - `AutoTurret.Save` writes `Pool.Get<RCEntity>()` on disk: a fresh message has a null password
    (not written), a recycled one "" (RCEntity.ResetToPool, Rust.Data/ProtoBuf/RCEntity.cs:27). The
    map sentry's pre save in sentry-target#10092 was vanilla's first (no password), its post
    recycled (""). `entity/msg_pool.rs` = `MessagePools` (was privilege's `NameIdPool`, renamed so no
    new resource type): PlayerNameID and RCEntity pools, fetch_max per save. The turret always
    rebuilds rcEntity (identifier from the record) instead of passing the record's through. Every
    loaded record with an rcEntity fills the pool: SaveRestore.Load deserializes each through
    Pool.Get and disposes them all at the load's end (SaveRestore.cs:306). A first try limited this
    to `live_save` and failed statediff's `a_loaded_window_saved_at_once_is_identical` (a plain
    boot load, siege-wire-s1's map sentry). Without the rule the 4 turret/hunt/deepsea entries each
    gained the map sentry's `rcEntity.password` state≠ (vanilla "", ours null).
    turret-hostile-s7 184, turret-flap-s12 213, vehicles3-deepsea 342, events27-halloween 31 state≠
    (= baseline), all PASS; RSF_VECTORS_SHUFFLE=3 clean.
  - sentry-target#10092 passes (known line dropped); cap-cargo-crane#43 keeps only its container
    UID diff (known). Vectors 1014 pass / 231 known / 0 fail.
  - Files read (events8): EggHuntEvent.cs:85-130 (Update's Cooldown, ServerInit's StartEvent),
    :300-328 (IncrementScore → QueueUpdate → DoNetworkUpdate 2 s), :442 (Cooldown cancels, kills);
    ExcavatorSignalComputer.cs:139 (InvokeRepeating ChargeThink 0,1), :220 (StopTransmitting 5);
    PuzzleReset.cs:626 (RespawnGroups 1); AutoTurret.cs:2719 (disk rcEntity from the pool);
    RCEntity.cs:27 (ResetToPool ""), :395 (null password not written); BaseEntity.cs:3019
    (couldSaveOriginally at ServerInit); bevy_ecs 0.20 world/mod.rs:185 (Disabled is a default
    query filter).
- fix-events7 (heli timers on invoke_lockstep, stacked on fix-events6):
  - PatrolHelicopterAI.DestroyMe (Retire 240 s, Awake at lifetime 0 1 s) and
    PatrolHelicopter.ClearFlares (DoFlare, flareDuration) on the handler (`events/lockstep.rs`).
  - Lifetime 0: vanilla's Awake returns after DestroyMe, but Update still runs with spawnTime 0, so
    the heli retires on its first tick past 180 s realtime (a second DestroyMe 240). Ours now keeps
    the AI (no wind invoke, no initial destination) with spawn_time 0.
  - Det A/B, scenario heli-timers (vanilla out/ev1/vheli1, pins out/ev1/pins-vheli1.json, ours
    out/ev1/heli2): see the push note for the row match. Ids differ by the boot gap (npc55).
  - Method: vanilla `determinism-run.sh` with RSF_DET_INVOKEREG=1 (+ RANDLOG/SPAWNS/RAND_SITES as
    the fix-events5 run), `replay bootpins`, ours `rsf-server +rsf.detfill +rsf.pins +rsf.scenario`
    under `RUST_LOG=rsf_server::invoke=trace`; compare vanilla 'A' dues with ours' "invoke add … due".

## World checks

| Check | Score |
|---|---|
| bradley / guns / road | 2065/2065, 429/429, 880/880 |
| bradley crew | 260/676 on master a25a56a2 (first diff dump 25: the bot's health 14.06 vanilla / 18.86 ours, crew fire = NPC brain; its fireballs from dump 34 follow) |
| airdrop, cargo, ch47 | 67/67, 19128/19128 (NPC poses to 1 cm), 6081/6081 (fix-events36) |
| cargo cranes (out/ev1/cap-cargo-crane) | 12943/12944 over 328 dumps (fix-events1) |
| heli main / guns / strafe3 / flee | 2072/2073 physx (fix-events36; 2072/2072 at fix-events34), 166/166, 672/672, 482/482; fireball dumps 0 |
| heli-f3 (out/ev23/heli-f3) | 3238/3238 over 358 dumps (3 past the census end); fireball dumps 0 |
| f15 (out/ev26/f15a) | 438/438 |
| halloween hunt (regress `events27-halloween`) | 0/33 actions differ, 0 unmapped |

| keycard puzzle (regress `events28-keycard`, ev28 r8) | 0/26 actions differ, 34 state≠ (= before the reset) |
| ch47 reinforcements (out/ev29/reinf1) | 1552/1552 over 435 dumps (fix-events36) |
| puzzle radiation (out/ev31/puzrad3) | 197/197 over 186 dumps |
| deep sea cycle (out/ev32/deepsea3) | 33936/33937, NAV 33937/33937 (fix-events41) |
| deep sea supplies (out/ev35/supplies1, `RSF_DEEPSEA_CYCLE`) | 46849/46850 (fix-events40, same cause) |
| launch site (w3500, out/ev37/launch2) | 738/738 over 124 dumps (fix-events39) |
| excavator (w3500, out/ev37/exc1) | 366/366 over 74 dumps (fix-events39) |

fix-events30 also re-ran every vehicle world check on the `player_sync_cycle` binary: vehicles
24865/25208, v2 4611/4611, v3 637/637, v4 635/637, boats 6674/6674, kayak 637/637, mlrs 799/903,
ram 903/903, horse 1001/1001, sub 3137/3137, trains 1937/1937 (all as documented before).

## Install at merge

- fix-events3: out/truth-stage/events1/components.json → out/truth/26139947/components.json
  (installed file plus `globalBroadcast` on 105 prefabs, nothing else changed; RSF_TRUTH_ONLY=components
  on 26139947-events1). Without it nothing spawns global (as before).
- fix-events1: none (cranes.json installed at batch 80).

- fix-events43: none of its own (fix-events42's and fix-events41's below still apply).

- fix-events42: out/truth-stage/events42/children.json → out/truth/26139947/children.json
  (installed file + corrected loose `diesWithRoot`; the dumper fix writes the same on the next
  `task truth`, SEED=12345 SIZE=1000 on 26139947-events12).

- fix-events41: out/truth-stage/events41/deepseaheights.json → out/truth/26139947/deepseaheights.json
  (new file, staged on 26139947-events12, SEED=12345 SIZE=1000; tools/truth DeepSeaHeightsDump
  writes it on the next `task truth`). Without it islands blit nothing (floor only).

- out/ev28/stage/spawngroups.json → out/truth/26139947/spawngroups.json (the installed file plus
  `$origin`/`$resetWorld` on all 24 active puzzles). The truth dumper change
  (tools/truth/src/SpawnGroupDump.cs) writes the same on the next `task truth`.
- Rebuild shared tap bins (new rand site `PuzzleReset.ResetTimer` reuse, new probes).
- fix-events29: nothing new to install (the reinforce capture lives in out/ev29/reinf1).
- fix-events30: out/ev30/install/radiation.json → out/truth/26139947/radiation.json (the installed
  file plus the two `twotier*` prefabs; without them the puzzle zone logs a warning and stays off)
  and out/ev30/install/spawngroups.json → out/truth/26139947/spawngroups.json (installed file plus
  `noPlayersResets`). Both dumper changes write the same on the next `task truth`. Gotcha: a fresh
  `SEED=12345` boot (out/ev30/stage) lists 809 groups where the installed dump has 717: never
  install a stage wholesale without diffing. Installed before batch 10.
- fix-events31: out/ev31/stage/deepsea.json → out/truth/26139947/deepsea.json (new file; the deep
  sea manager's content refs; tools/truth DeepSeaDump writes the same on the next `task truth`).
  Rebuild shared tap bins (RandCensus patches `DeepSeaManager.GeneratePortalDirections`, new
  `rsf.deepsearefs`, deep sea `rsf.dumpev` lines only while it is open/busy).
- fix-events32: out/ev32/stage/deepsea.json → out/truth/26139947/deepsea.json (the installed
  refs plus `spawners`, `crateSpawnPoints`, `portalBounds`, `hackableLockedCratePrefabs`,
  billboard prefabs, `EndWipeRadiationCurve`, `wipeSteps`; DeepSeaDump writes the same on the
  next `task truth`). Without it the deep sea spawns no groups. Rebuild shared tap bins
  (ScenarioDeepSea's group spawn lines, `deepsea-groups`).
- fix-events33: out/ev33/stage2/deepsea.json → out/truth/26139947/deepsea.json (ev32's plus
  `islandNavMeshes` and `excavatorSignalComputers`; diffed: nothing else changed). Without it the
  islands register no navmesh (live navigation only).
- fix-events34: nothing for out/truth or out/physics. Rebuild shared tap bins (ScenarioDeepSea:
  a signal computer's group spawn line adds `<flags> <chargePower>`).
- fix-events35: nothing to install (no truth, physics or tap changes).
- fix-events37: no truth/physics install. Rebuild shared tap bins (ScenarioEvents dumps
  DieselEngine, ExcavatorArm, ExcavatorOutputPile; absent on 1000/12345 and 2000/2026).
- fix-events36: out/ev36/stage/ch47.json (installed by main). tools/truth BradleyDump adds
  `launchSite` (null on 1000/12345 and 2000/2026: nothing to install for the shared truth).

## World 3500/12345 (launch site + excavator)

All under out/w3500-12345/ (~470 MB), never the shared dirs:
- `m2/proceduralmap.3500.12345.289.{map,sav,navmesh}` (`SEED=12345 SIZE=3500 OUT=… OCC=… tools/map-sav.sh`).
- `occlusion/…_occlusion_3.dat`, `truth/` (`SAVE=… DEST=… TRUTH_BIN=out/w3500-12345/truth-bin
  tools/truth-run.sh`; bradley.json from the later `RSF_TRUTH_ONLY=bradley` run in truth-launch/).
- `physics/scene.3500.12345.txt` (`ORACLE=scene MAP=… TRUTH_BIN=… tools/physics-oracle.sh`),
  `physics/colliders5.{bin,bv4}` (rsf-physics bake `--map`/`--scene` this world; bv4-bake),
  `building/placement.json` + `combat.json` (placebake: build-wide, same as shared).
- No pruner dump (`task physics:pruner` with `OUT=`). Captures: out/ev37/launch2, out/ev37/exc1
  (out/ev36/launch1 predates the excavator dump tokens).
- World checks on it: `RSF_WORLD_M2=out/w3500-12345/m2/proceduralmap.3500.12345.289
  RSF_WORLD_TRUTH=… RSF_WORLD_COLLIDERS=… RSF_WORLD_PLACEMENT=…` (tests/event_world.rs).
- Vanilla on it: the det run's start frame is the spawner's `Start`; the Bradley spawns at f96.

## Next

1. Deep sea TODOs (EVENTS.md § Deep sea): notification, planter boxes, edge radiation volumes,
   the close's `DeepSeaGroup` / layer-5 grid order. Check `deepsea_cycle_matches_vanilla` (full;
   tap bin out/tap-bin/ev34).
   Spawn groups' StoredRotation (fix-events35) touches every group spawn's colliders: run the
   spawn/loot regress entries in the gate.
   Negative result: ignoring the same frame's spawns in the space check fixed some ore points
   and broke barrels'; the ore diffs were census draw order (gatherfarm's frame_span fix).
2. Toasts unchecked (no connection in lockstep). `NoPlayersIOReset`: caboose only (trains line).
3. w3500 checks (fix-events37): both left diffs are shared — (a) the f128 `PuzzleReset.Start`
   restart (85 `ResetTimer` draws) ours lacks; AIZ puzzle 5245's line from f164; (b) excavator
   piles' restored rotation 1 ulp. Excavator: a capture where piles exist (vanilla's `Init` finds
   none here) to check `ProduceResources` payouts; `EngineSwitch` via a real RPC.
   CH47 reinforcements: bigmap landing zones still missing from truth ch47.json.
4. Heli main physx 2072/2073 (fix-events36 § heli): find why debris #1 outlives vanilla's by
   one dump (ValidBounds kill at its fall through the world).
4. Dive sites: the heli main check fills the real populations (2072/2072, ~6 min;
   `event_world_cases::populations`, shared with npc_world). Pins: `RSF_EVENT_DIVE_PINS=1`.
2. Bradley crew: its first diff is NPC brain fire (NPC line's, not ported here).
3. Safe zones in other lines (not this one's): NPC brains (`npc/brain/sense.rs`, `host.rs`
   `in_safe_zone` stubs), animals (`animal/brain/sight.rs`, BaseNPC2 by bounds), turrets
   (`autoturret`), BoatAI, siege (`vehicle/siege.rs` driver), ballista (`ballista/fire.rs`),
   attack heli rockets (`engine/rockets.rs`: `InSafeZone` false), player-side effects,
   `TriggerSafeZoneOverride`. Vehicles re-evaluate `Reserved10` on safe zone changes only.
4. Coverage table: docs/server/EVENTS.md § Coverage. events27 ported the Halloween hunt (checked),
   the vendor's event gate (no ring road on either test world: the vehicle needs a ring-road world
   first, plan in § Travelling vendor) and CH47 reinforcements (unchecked: bigmap landing zones
   missing from truth ch47.json, which is the 1000 world's; the repro bot never saw the crate it
   spawned on the rig at (828, 36.1, −441), maybe the rig lies outside the network grid).
   events28 ported `PuzzleReset` (ResetTick, DoReset, TryForceReset, `debug.puzzlereset`) and
   `CardReader`; `WipeTimer` is absent on both worlds (vanilla RCON confirms), so the
   F15/road-Bradley wipe gate never passes there. Missing, by value: Excavator, launch site
   `BradleySpawner`, DeepSea opening.
5. Fireball merge (`UpdateIsStationary`'s `CanMerge` branch, `AddLife`) once flame turret or
   flamethrower fireballs spawn.
6. Capsule probe left: `PressButton (2)/big_button` (probe 6163) is 1 ulp off since the reroot.
7. Cargo NPC poses' last ulps (deck hits on hull shapes); layout colliders may be what vanilla hits.
8. Pruner: b2 insert/remove for entities spawned after the dump; a bigmap tree (regress world).
   Dive site pins are dynamic colliders; ties with them are not pruner-ordered.
9. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.
10. `task physics:worldmodels` must be re-run on a new build (it bakes the gib sources too).

## Gotchas

- Repro on our own clone: `BOTFARM_REPRO_RUN=ev27 TAP_BIN=out/tap-bin/ev27`, `up --server-dir
  /srv/agents/work/rust-builds/26139947-ev23 --port 29770` (`--world default` for 1000/12345). A new
  rand site needs tools/tap/src/RandTap.cs and a fresh `up` (tap-run rebuilds it); `up` restarts
  the run counter, overwriting r1….
- Per-frame dumps: a scenario range needs the step (`33-370/1`). A scenario outside data/:
  `SYSTEM=../../out/<dir>/<name> PROBES=… VEC_OUT=out/…` (vectors-run writes data/vectors otherwise).
- Captures need `RSF_DET_RANDLOG=1`, and `RSF_DET_INVOKES=0-<frames>` when invoke order or any
  randomized invoke's jitter matters (without it DoTick draws are unkeyed).
- A draw made only inside a generic helper (`ListEx.GetRandom<T>`) has no census record: patch
  its non-generic caller in RandCensus.Arm's explicit list.
- The check's "draws vanilla doesn't make" keeps only 64 entries (DoTick jitter fills it): for a
  site's misses run with `RUST_LOG=lockstep=debug` and grep `fill: no <site>`.
- Lockstep `SimTime` ≠ `Time.time` (+0.032 in heli-main): fixed-step and invoke timing compare
  against `determinism::start::time`.
- The heli trajectory depends on the probe set (sea waves follow wall time); each capture is
  self-consistent because the check pins its own `GetHeight` returns.
- The event world checks replay the scenario lines vanilla's log ran, not data/scenarios: a new
  command needs a new capture. `RSF_HELI_*` paths must be absolute (the test runs in the crate).
- Run one event check without a build: the sim-profile lib test binary under
  /srv/agents/cache/cargo/…/sim/deps/rsf_server-<hash> with `--exact <test> --ignored`, cwd
  crates/rsf-server.
- A tap `ev` dump's lines print before its `scenario fN: rsf.dumpev` line.
- Ship riders appear in the tap dump only once parented (TriggerParent at the next physics step).
- `rsf.call #<netid> Kill` works in both (save entities keep their net ids).
- `rsf.hit … Explosion` on the Bradley deals 35 % (its protection): 600 raw is 210.
- `tools/fixgate.sh` builds the working tree once it gets the build lock, which can be many
  minutes after you start it. Don't edit crates while it waits.
- A body with interpolation (Bradley): `Update` sees the interpolated pose (BRADLEY.md § Pins).
- The native `sweepCapsuleCapsule`'s first capsule is the shape, the second the swept sphere.
- The native box sweep's distance-0 hits are initial overlaps: Unity drops them.
- `tools/physics-oracle.sh` takes `SAVE=<.sav>` to boot vanilla on a save; each oracle run boots
  fresh dive sites (random junkpiles), so answers near them differ between runs.
- PhysX registers the heightfield sweeps at runtime: the static sweep tables hold an
  "unregistered" stub in the heightfield slot; the real function is in the GOT slot the
  registration function copies from.
- World seed: anything seeded by World.Seed (decor, spawns) at boot needs the real map's
  WorldInfo before `Sim::new`, not after.
