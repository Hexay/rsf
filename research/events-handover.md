# Events handover (scheduled events + patrol heli)

Own worktree per branch (out/ symlinked); goal: vanilla 26139947 parity incl. world state, real ports only.
Facts live in docs/server/EVENTS.md (cargo, CH47, hunt, puzzles, deep sea, excavator, § Coverage, § Checks),
docs/server/HELI.md, docs/server/BRADLEY.md, docs/physics/PHYSICS.md (§ Pruner order, § Sphere sweeps),
docs/server/NPCS.md § Fresh boot (boot pins). Finished passes: `git log -p -- research/events-handover.md`
(fix-events10–43 old line, then fix-events1–11 of the events1 agent).

## Start here

- Work comes from `task port:queue -- --ready` (callees first); ai, vehicles and electricity lead overall.
  Divergence hunting only for a regress entry that blocks the merge wave.
- Each fix branch starts from origin/master, never stacked on the previous fix branch (old notes say
  "stacked on fix-eventsN": ignore that). Bigger branches, landed in batched merge waves.
- Progress: `porttags progress --merges`.
- fix-events11 (turret RC = vanilla's RCEntity pool, `entity/msg_pool.rs`) is on master. Every save load
  fills the pool, one message per record holding an rcEntity (SaveRestore.Load Pool.Get + dispose,
  SaveRestore.cs:306); a live_save-only rule failed the statediff roundtrip test. Follow-ups: queue 1.

## Breadth (round 2, fix-port-events)

- CH47AIBrain states: one tag per GetWeight / CanInterrupt in `events/ch47/weights.rs`, wired;
  airfield-call branches (Active/IsRespondingToAirfieldCall, `Ch47Data::airfield`, never active)
  in DropCrate weight/CanDrop/StateEnter/StateThink. `CH47DropZone.Used` is a TODO(exact).
- Unwired `*_port.rs` (pub fn + `#[crate::probe::hit]`, Vector-Skip trailers): bradley/wheels_port,
  cargo/{harbor_proximity_port, sub_entities_port}, ch47/controller_port, heli/{init_port,
  sync_vars_port}, events/{map_marker_port, convars_port, misc_port, seasonal_port}, spawn/{checks_port, nav_ready_port},
  spawn_group/{group_port, puzzle_port}. Visibility only: `bradley::spawner::{spawned, do_respawn}`,
  `npc::brain::{zone_for_point, zone_index_sleeping}`, `spawn_group::retire`.
- Tags fixed on existing code: `SpawnDistribution.Sample(Vector3&,…)` hint, `ByteQuadtree.get_Root`.
- Left inline (exact pass: tag or call the port): HackableLockedCrate.Init/Load
  (`loot/hackable.rs::server_init`), SpawnGroup.GetSpawnDelta/Variance (`spawn_group/{tick,
  anchored,npc}.rs`, player scale 1), JunkpileNPCSpawner.Spawn (`spawn_group/spawn.rs:63`),
  BradleyAPC wheel writers (pinned; `drive::do_physics_move` keeps the decisions),
  NPCSpawner.SpawnInitial (`spawn_group/spawn.rs:24` SpawnGroup.SpawnInitial + `deep_sea_nav.rs`).
- Not ported (engine/data missing): NPCSpawner.PostSpawnProcess (HumanNPC loadout,
  navigator path, virtual zones), EnvironmentManager.Check (no EnvironmentVolumes in ours), DensitySpawnPopulation.AnyBlockingNpcInRadius
  (BaseNPC2 brains query), ConvarControlled{SpawnPointPopulation.GetSpawnPosOverride/Initialize,
  SpawnPopulationRail.GetSpawnPosOverride/SubFill} (BaseSpawnPoint registry, TrainTrackSpline sidings),
  RustNavmesh.SamplePosition (rsf-nav, airt's line), PuzzleReset.TryDDrawAIZone (debug draw),
  PoolableEx.AwakeFromInstantiate (no GameObject pooling); core owner-`-`
  callees (BaseMountable.GetMounted, GameObjectEx, GameManifest, PrefabAttribute, RoomOcclusion*,
  Spawnable.*, BaseEntity.Load/FindBone; for XMasRefill/SantaSleigh/HalloweenDungeon also
  MonumentInfo.IsPowerPlant, Powergrid*, TerrainIgnoreGrid/TerrainCollision, OnParentSpawningEx):
  fix-port-world's.
- `TODO(exact)` added: 36 (`git diff <merge-base> -- crates | grep -c "^+.*TODO(exact)"`).
  No `Env` methods (rsf-server only). Queue position: events/spawn owned methods left are the
  inline / not-ported lists above (`task port:queue -- events|spawn`).

## Exact pass (fix-exact-ev)

Playbook: docs/server/EXACT-PASS.md. Measure with `task port:progress -- --systems`.
- `events::server_init` dispatches per class, and per-entity loops are untagged. A `#[hit]` on a dispatcher or
  loop marks the tag on every entry; that was the false-hit source.
- Saves follow one pattern: an untagged `save` wrapper plus a tagged `save_<kind>`.
- Split into one fn per vanilla method (byte A/B):
  - HackableLockedCrate (`loot/hackable.rs`): Load, Init, IsBeingHacked, IsFullyHacked.
  - NPCSpawner.SpawnInitial (`spawn_group/spawn.rs`).
  - Spawn clocks: `group_port::awake_clock` and `spawn_delta_variance`.
  - SpawnRepeating refreshes delta/variance.
- CargoShip.Spawn/ServerInit and JunkpileNPCSpawner.Spawn stay merged. No regress entry reaches them,
  so a split would need vectors (a TODO(exact) on cargo `server_init`).
- Heli vectors: probes `data/vector-probes/server/heli.toml` cover 59 fns.
  - Selection keeps the old files plus ≤12 passing fresh records per fn. The raw captures are in
    out/exactev/vt; re-select with the scratch `select.py` approach.
  - Extend `part_fields!` in `heli/vector.rs` for each "not settable" skip.
- The bench restores weakspot health from `weakspothealths` (vanilla's live state). Without it the flee
  captures fail (600/0 vs 900/500).

Blockers (left open):
- `_targetSet` has a setter (fix-capture, `heli/vector.rs`: new players get a zeroed TargetInfo):
  IsAlreadyInTargets passes 4/0/0. `_targetList` (TargetInfo leaves) still has none, so UpdateTargetList and
  AddNewTargetsToList have no stored vectors; stored DoMachineGuns (10) and State_Patrol_Think (12) pass.
- AIThink still skips on one unsettable field after another. `timeBetweenRockets` is next; it is a
  part_const.
- PatrolHelicopter.ServerInit skips on `ResetLifeStateOnSpawn`. Awake and InitializeAI skip with "no this":
  the harness has no pre-spawn host.
- probes-gen records no args for State_Move_Enter, TryMove, OrbitInit, OrbitUpdate or State_Orbit_Enter.
- Static `TerrainMeta.Size` is not settable, so FindValidDestination and the Random*Destination fns skip.
- MoveToDestination `_lastPos.y` and TerrainPushback `pushVec` are off by ulps. GetAppropriatePosition is
  off by 1 ulp. The cause is the SphereCast hit distance (see the ballista-aim memory).
- CH47 brain (`ch47/weights.rs`, 15 tags; fix-capture: scenario `ch47-brain.txt`, probes `server/ch47-brain.toml`,
  raw capture out/capture/ch47-vec). Verified: IdleState.GetWeight, LandState.CanInterrupt,
  DropCrate.ActiveAirfieldCall (no Ch47 part; terminal statics `ch47/vector.rs`). The 12 taking `&Ch47` need a Ch47
  decoder AND probes that record the brain: a state's `this` is a bare plain-class node and the CH47 entity is no
  node (no TimeInState, mainInterestPoint, Age, numCrates of the host), so probes-gen's keys can't build it.
  PatrolState.ActiveAirfieldCall is a secondary tag (only the first is recorded). EgressState.CanInterrupt and
  DropCrate.CanInterrupt/IsRespondingToAirfieldCall weren't reached in 600 frames.
- Bradley has no ProbeHost and only hand invokers. Its vectors are a separate job.
- TODO(exact) left: 37. Resolved: harbor Vector3.Lerp and heli InitializeAI (now wired, realtime).

## Tools

- Det A/B for an invoke family (vanilla 'A' rows of det-invokereg vs ours' "invoke add … due"):
  - Vanilla: `tools/determinism-run.sh` with `RSF_DET_INVOKEREG=1 RSF_DET_RANDLOG=1 RSF_DET_SPAWNS=64`
    and `RSF_TAP_RAND_SITES` = NPCS.md § Fresh boot sites + loot, on a cloned install.
  - Pins: `replay bootpins <vanilla dir> out/<run>/pins-<name>.json` (writes `boot`; regenerate older pins).
  - Ours: `rsf-server +rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav +rsf.pins <pins>
    +rsf.lockstep 0.03125 +rsf.detfill <vanilla dir> +rsf.scenario <scenario>` with
    `RUST_LOG=rsf_server::invoke=trace`; grep "invoke add". Kept runs: out/ev8/{vhunt1,hunt1}
    (data/scenarios/hunt-timers.txt), out/ev8/{vexc1,exc1} (excavator-timers.txt).
- Event world checks: `task events:world` / `tests/event_world.rs` (EVENTS.md § Checks; HELI.md § Checks).
  One check without a build: the sim-profile lib test binary under /srv/agents/cache/cargo/…/sim/deps/
  rsf_server-<hash> `--exact <test> --ignored`, cwd crates/rsf-server; `RSF_HELI_*` paths absolute.
- Deep sea scores: out/ev43/{build,check,scores,ds,kbis}.sh (hardcode worktree rf-events12 and overlay
  out/ev43/truth; the staged files it overlaid are now installed, so `TRUTH=out/truth/26139947` works).
  out/ev40/killdiff.py (kills per prefab vs vanilla det-spawns), out/ev42/{dwr,geocmp}.py.
- World 3500/12345 (launch site + excavator): all under out/w3500-12345/ (m2, truth, physics, building),
  never the shared dirs. Check env: `RSF_WORLD_M2=out/w3500-12345/m2/proceduralmap.3500.12345.289
  RSF_WORLD_TRUTH=… RSF_WORLD_COLLIDERS=…/physics/colliders5.bin RSF_WORLD_PLACEMENT=…/building/placement.json`.
  A full run is ~25 min; out/ev37/launch-short / out/ev38/launch-short (symlinks + truncated server.log)
  run it in ~1 min. No pruner dump for w3500.
- Map seed scan is finished (tools/map-scan.sh; out/ev35/mapscan3.log): 3500/12345 is the approved world;
  no 3000 seed has launch site or excavator. Don't rerun it.
- Heli: `crates/rsf-physx/target/release/mesh-sweep-check --cast "<hex: ox oy oz dx dy dz r max mask>"`
  (r = 0 raycast; build with `--manifest-path crates/rsf-physx/Cargo.toml`). `rsf.hit <target>
  <attacker> <amount> <DamageType> [bone]` = scenario damage through `OnAttacked`.
- Repro on own clone: `BOTFARM_REPRO_RUN=<tag> TAP_BIN=out/tap-bin/<tag>`, `up --server-dir
  /srv/agents/work/rust-builds/<clone> --port <p>` (`--world default` = 1000/12345); `up` resets r1….

## Live queue

1. Turret RC follow-ups:
   - RCEntity pool for CCTV_RC / OrientableLight saves (`entity/msg_pool.rs::pooled_rc_entity`): they
     still write password "" always and CCTV a null identifier on disk; vanilla's pooled message resets
     both to "". Their network saves feed the pool too.
   - Re-run the hunt-timers / excavator-timers det A/Bs (Tools; vanilla dirs stay valid): npc69's
     SendGlobalNetworkUpdate one-shot is on master and reorders the shared invoke handler.
2. Dump-249 tower ulps: `cargo_crane_matches_vanilla` 12943/12944 (out/ev1/cap-cargo-crane), a carried
   container's pos.x 2 ulps (`ServerTowerGrab.position` through the crane hierarchy while it turns,
   `events/cargo/crane/tower.rs`).
3. ch47-reinforce recapture: regenerating data/vector-probes/server/ch47-reinforce.toml adds
   `roots = ["BaseMountable.Mounted"]`; recapture. SpawnPassenger's 8 vectors still skip (pre
   `allowedGestures` not settable).
4. Template child world rotation (3 Door known vectors, vehicle seats/modules, saddles): vanilla likely
   spawns the child at parent·template, then SetParent(worldPositionStays) re-derives local (1 ulp; Door
   5148 needs local w 0x3f350500 vs children.json 0x3f350501). Needs the container's spawn-time rotation.
   Tried and reverted: 88e27cb5, 747006ff.
5. Known vectors waiting on other lines: TrainSignal.ServerInit #0–2 and the other ServerInit knowns on
   `transform.hasChanged` (NPC line queue 5); cap-cargo-crane#43/#48 container-UID knowns
   (sentry-target#6231; map sentry 1036's container UID 0 in vanilla's live save is unexplained).
6. Net-id offsets in the event A/Bs: npc68 fixed the boot gap (`SpawnPins::boot`); regenerate the ev8 pins
   with `boot` and confirm ids now match (hunt 3576 vs 3574, excavator 7829 vs 7607 before).
7. Deep sea leftovers (EVENTS.md § Deep sea):
   - Ghost-ship nested entities: ours spawns none (truth children `rootGone`: JunkPileWater on land kills
     itself in Spawn). Dump JunkPileWater at (−5900, 0, 0), adopt those roots (`dwr.py`), then drop the
     root's baked copies of embedded children in `navbuild::collect`. geocmp baseline 3577/4117 identical.
   - Vending markers: vanilla spawns its 10 at the open (f4463); check ours' frame.
   - deepsea3 cycle 33936/33937, supplies1 46849/46850: the DeepSeaManager row ends one dump early.
   - Islands' type order shifted by one placement (content order).
   - Entrance portal's DoServerDestroy clear; fog, foodTollPaid, Physics.SetBounds (no state in ours).
   - ServerInit vectors skip on `RoomOcclusionManager.PortalStateVersion` (counts Door Open flips,
     Door.cs:1635; needs a new resource: query order). DeepSeaFloatingCity.ServerInit skip
     (`couldSaveOriginally`, custom invoker `deep_sea_load::city_server_init_vector`).
   - `BoatAI` `BoatDied` (TODO in `boat_ai::kill_all_remaining_scientists`).
8. w3500 ports: AIZ `PuzzleReset` box branch (TODO; vanilla's `GetAIZone` is null on w3500).
   Excavator payouts: capture data/scenarios/excavator-piles.txt (`ProduceResources`), `EngineSwitch` via
   a real RPC. Full launch/excavator checks last ran 738/738, 366/366 (fix-events39).
9. CH47 reinforcements on bigmap: landing zones missing from truth ch47.json (it is the 1000 world's).
10. Heli (HELI.md § Ported "Not ported"): a zone's parent entity, `CreateMapMarker`, `FleeMarkerId`
    syncvar, `SeekerTarget`, the lock fireball's parenting, `deepsea.enabled 0`; orbit strafe has no
    capture (scenario: a danger-zone strafe starting while orbiting).
11. Heli main physx 2072/2073 (out/ev21/heli-main): HelicopterDebris#1 at dump 105 (y −494) outlives
    vanilla's by one dump (ValidBounds kill at its fall). Not diagnosed.
12. Vector setter gaps (skips): ServerInit_Interference (`Vis.colCount` static: add to exclude.txt and
    recapture), Scan RunJob (`authDirty`), Tick RunJob/RunScheduledTick (`AttachedWeapon`, `aimCone`),
    ObjectVisible (`sightRange`), IsEntityHostile (`unHostileTime`), turret SetTarget/TargetScan/
    TargetTick/FireGun (hand invokers needed).
13. Fireball merge (`UpdateIsStationary`'s `CanMerge`, `AddLife`) once flame turret / flamethrower
    fireballs spawn.

Parked (hunt-era, no concrete port; pick up only if merge-blocking):
- Bradley crew 260/676: first diff is NPC brain fire (NPC line).
- Capsule probe 6163 `PressButton (2)/big_button` 1 ulp since the reroot.
- Cargo NPC poses' last ulps (deck hits on hull shapes).
- Pruner b2 insert/remove for entities spawned after the dump; a bigmap tree.
- `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.
- Toasts unchecked under lockstep (no connection).
- Safe zones in other lines' stubs: `npc/brain/sense.rs`, `animal/brain/sight.rs`, autoturret, BoatAI,
  `vehicle/siege.rs`, `ballista/fire.rs`, attack heli `engine/rockets.rs`, `TriggerSafeZoneOverride`.

## Gotchas

- Read lockstep's `determinism::start::time`, not `SimTime` (vanilla `Time.time` + an offset) for fixed
  steps, invoke dues and charges.
- A det A/B whose vanilla loaded a save needs `+rsf.save`; pins come from that scenario's own vanilla run.
- Captures need `RSF_DET_RANDLOG=1`, plus `RSF_DET_INVOKES=0-<frames>` when invoke order or a randomized
  invoke's jitter matters. A world check compares only dumps up to det-done.json `frames`.
- Event world checks replay the scenario lines vanilla's log ran, not data/scenarios: a new command needs
  a new capture. A scenario range needs a step (`33-370/1`).
- A draw made only inside a generic helper (`ListEx.GetRandom<T>`) has no census record: patch its
  non-generic caller in RandCensus.Arm's explicit list.
- "Draws vanilla doesn't make" keeps 64 entries: for one site use `RUST_LOG=lockstep=debug`, grep
  `fill: no <site>`.
- Reading any `Rigidbody` property in a tap syncs transforms and hides pose-sync bugs.
- Don't store a rotation twice (`StoredRotation::new` stores again; store is not idempotent).
- A new component on events entities moves archetypes (query order): keep state on an existing resource.
- The deep sea f3235 drift in deepsea4/5 is the tap's own (ScenarioDeepSea dump line): deepsea3 stays the
  default capture.
- Truth stages: diff before installing (a fresh SEED=12345 boot listed 809 spawn groups vs installed
  717); `tools/truth-run.sh` defaults SEED=1.
- `tools/physics-oracle.sh` boots fresh dive sites each run: answers near junkpiles differ between runs.
- `task physics:worldmodels` must be re-run on a new build (it bakes the gib sources too).
- World seed: anything seeded by World.Seed at boot needs the real map's WorldInfo before `Sim::new`.
