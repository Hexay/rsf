# Scheduled events

`events/`: the world's `EventSchedule`s and the airdrop. Data = truth `events.json`
(tools/truth `EventDump.cs`): each schedule (`EventSchedule.allEvents` order: name, type, key,
hour range, its `TriggeredEvent`s) and the event Rigidbodies (`bodies`: mass, drag, colliders,
and the spawned body's `centerOfMass`).

## Schedules (`schedule.rs`)

- `OnEnable` draws `hoursRemaining` (`Random.Range(min, max)`), then `RunSchedule` every 1 s:
  hours since the last run from the `TOD_Sky` clock (`CountHours`; × tick rate for
  `EventScheduleDynamicTickrate`), `Trigger` at 0 → new hours, `Random.Range(0, n)` picks a
  `TriggeredEvent`, `RunEvent`.
- Only `TriggeredEventPrefab` with a ported target (`events::PORTED`: the cargo plane, the patrol
  helicopter (docs/server/HELI.md), the cargo ship, the CH47, the F15) and `RoadBradleys`
  (docs/server/BRADLEY.md) run: the target
  spawned at the origin (its `TriggeredEventSpawn` first: `events::triggered_event_spawn`), `Client_DoWorldNotification`
  to active, connected, awake players when `shouldBroadcastSpawn`. `EventScheduleWipeOffset`
  (F15, road Bradleys) never runs: it needs `WipeTimer.serverinstance`, and neither test world
  places a `WipeTimer` (prefab 2783201446; vanilla's `wipetimer.printwipe` on 1000/12345 replies
  "WipeTimer not found!"). `server.events` off stops them all.
- Console: `eventschedule.triggerevent <name>` (admin table).

## Airdrop

- `CargoPlane` (`cargo_plane.rs`): `RandomDropPosition` (up to 100 `Vector3Ex.Range` tries against
  the prefab's `SpawnFilter`; the monument `PlacementMap` is not checked) unless a supply signal
  set one; `UpdateDropPosition`: a random heading, start/end 2 world sizes out at
  `HighestPoint + 250`, `secondsToTake = distance / 50 × Range(0.95, 1.05)`. `Update` from the
  frame after spawn, in net id order: at half way it spawns `prefabDrop` (global broadcast)
  where it stands, then lerps; dies at the end. Global broadcast (no `ValidBounds` kill).
- `SupplySignal` (`supply_signal.rs`): its fuse runs `Explode` (no blast): a cargo plane with
  `InitDropPosition(position ± 20 m)`, smoke (On), `FinishUp` (kill) after 210 s.
- `SupplyDrop` (`supply_drop.rs`): parachute (Reserved3) unless a save loads, locked 300 s,
  `CheckNightLight` every 30 s; `OnCollisionEnter` (layer mask 0x40A10111) removes the
  parachute and unlocks it. Loot is the `LootContainer`'s.
- Fall (`fall.rs`): PhysX's free fall at the 1/16 s fixed step on vanilla's `Time.time` grid,
  `v = (v + g·dt)(1 − drag·dt)` on the centre of mass, the transform `com − centerOfMass`: bit
  exact. The landing is approximate (corner rays, rests level at the mean ground height): within
  ~10 cm of vanilla, which tips and slides on contact.
- Not ported: the `NetworkPositionTick` jitter (`InvokeRandomized`) of planes and drops.

## Cargo ship

`events/cargo/`. Data = truth `cargo.json` (tools/truth `CargoDump.cs`): `OceanPatrolFar`, each
harbor's approach node and path nodes (`maxVelocityOnApproach`), the FerryAvoid triggers, crate
spawn chains, the hull's water line, layouts and crate prefabs. The first ServerInit recomputes the
approach nodes over the physics scene (`CalculateHarborApproachNodes`; a mismatch with the dump
warns; checked in `a_saved_cargo_ship_restores`).

- Spawn: `TriggeredEventSpawn` (`RandomPointOffshore`, water surface), the layout draw, the hull on
  the water line, `FindInitialNode` at 2 s (nearest patrol node not crossing a FerryAvoid).
- `FixedUpdate` on vanilla's 1/16 s steps: the patrol path walked backwards, turn and throttle
  lerps (Mono), the transform moved directly (no PhysX). `Transform.Rotate(World)` is
  UnityPlayer's SIMD `RotateAroundInternal` (`rsf_physics::math::unity::rotate_around_root`: a
  polynomial sincos with ~2⁻²⁴ absolute error); the harbor approach slerps to `LookRotation`.
- Harbor: approach, dock (`dock_time`, the crane delay draw, loot refresh, harbor flags), leave,
  back on the path; egress (Reserved8, FerryAvoid ±7° rays, radiation count, `DelayedDestroy`).
- Loot rounds: 1 hackable, 1 elite, 4 military, 4 normal crates on random free slots, spawned at
  the slot's stored world pose and parented keeping it; the horn (`PlayHorn`, repeating 8 s).
- Invokes go on lockstep's `InvokeHandler` when there is one (LateUpdate order: a 0 s invoke queued
  by a running one waits a frame), else `entity::invoke` (`cargo/timers.rs`).
- Scientists: the chosen layout's `NPCSpawner`s (cargo.json `spawnGroups`, 13 in layout 0, 15 in
  layout 1) wake with the layout draw as anchored groups (`spawn_group::anchored`: `LocalClock.Add`,
  `SpawnInitial` at 1 s, run in reverse dump order as vanilla's net ids show). Points sit on their
  `$chain` under the ship's pose at spawn time; `DropToGround` hits the hull, the ship's library
  colliders moved there (a body created at the origin: `instantiate_moved_body`); the NPC enters
  `TriggerMain` and is parented keeping its world pose at the next fixed step. No brains
  (`ai.think` off in the capture). Gap: 10 of the 15 local poses are ulps off (the deck hit on
  some hull shapes), so the check compares ship NPCs to 1 cm; `npc_spawn_on_cargo_ship`, the
  navmesh wait and the `triggerParents` volumes themselves are not read.
- Harbor cranes (`cargo/crane/`; truth `cranes.json`, tools/truth `CraneDump.cs`: crane fields,
  tower grab chain, stacks per live crane, the ship's container destinations per layout): the
  approach clears the ship's containers and refills each crane within 150 m of the path's middle
  node; docking queues moves (`AssignDestination`, the 0.1–0.15 × dock_time stagger draw);
  `CountdownDelay`/`ProcessCraneMovement` run as per-frame invokes; containers parent to the ship
  on drop and die when it leaves. A crane `cranes.json` doesn't list stays inert. Arm/support
  visuals (`UpdateArm`) are client-only state and not ported.
- Not ported: `HarborProximityManager`, `BuildingCheck`, the radiation volume.

## CH47

`events/ch47/`. Data = truth `ch47.json` (tools/truth `Ch47Dump.cs`: drop and landing zones of the
world it ran on, dismount points, seat anchor chains, the dropped crate's body) + the prefab's raw
fields (entities.json).
- The prefab is `globalBroadcast` (MainIsland, group 2: vanilla's root snapshot; truth has no
  field for it, `ServerInit` sets it); its marker and seats inherit the group.
- `TriggeredEventSpawn` offshore, `ServerInit` (`CheckSpawnScientists` 0.25 s → `SpawnScientists`:
  four `scientistPrefab`s ahead + one behind, or `dismountablePrefab`s by the landing zone's
  dropoff scale; each mounted on the nearest free seat, `GetIdealMountPoint`).
- `brain.rs`/`states.rs`: `CH47AIBrain` each fixed step: Idle, Patrol (`CH47PathFinder`: an
  unvisited monument, 30 m over a 20 m sphere's ground), Orbit (anger invokes), Egress (8 km off,
  `DelayedKill` after 300 s), DropCrate, Land (dismount one per 0.5 s, age out).
- `flight.rs`: `VehicleFixedUpdate` (default input, `MovementUpdate` forces, night flags,
  `CalculateDesiredAltitude` with altitude protection's two sphere casts, `MaintainAIAltutide`).
- The body is PhysX (forces/torques): live, `body.rs` integrates a lone body (not exact); the world
  check and replays pin vanilla's pose/velocities per fixed step from probe.jsonl's
  `VehicleFixedUpdate` records (`pins.rs`). Pin 2: `CalculateOverrideAltitude`'s return snaps to
  vanilla's when within 1 cm: over the oil rig its sphere sweeps hit boxes/capsules, whose PhysX
  sweeps are not bit-exact (docs/physics/PHYSICS.md; 163 snaps of 2–8 ulps in `ch47a`).
- `DropCrate`: the hackable crate 5 m below at a random yaw, `SetWasDropped`, falling by
  `events::fall` (its `hasLanded` when it lands). Off the map it lands on the `TerrainMargin`
  planes (rsf-physics `world/margin.rs`).
- NPC deaths dismount their seat (`EnsureDismounted`); `ValidBounds` kills NPCs outside the world.
- Reinforcements (`reinforce.rs`): `HackableLockedCrate.StartHacking`'s `HackingStarted`
  (Vis.Entities 20 m, mask 257) reaches the oil rigs' `ReinforcementsListener` → `TryCall`: a
  landing CH47 `startDist` (500) out from the closest landing zone, away from the world centre.
  World check `ch47_reinforce_matches_vanilla` (data/scenarios/ch47-reinforce.txt, `out/ev29/reinf1`,
  `rsf.call <crate> StartHacking` without a player): 1552/1552 over 435 dumps. Riders sit on
  their anchors through `BaseMountable.PlayerSyncCycle` (`vehicle::mount::player_sync_cycle`,
  ServerMgr.Update: after the fixed steps, before invokes and the scenario postfix); synced only
  late in the frame, the passengers lagged one fixed step of the climbing heli. Truth's
  landing zones are the 1000/12345 world's (bigmap's rigs need their own). The bot repro
  (`data/repro/oilrig-hack.txt`) never lists the spawned crate.
- World check `ch47_matches_vanilla` (`out/events9/ch47a`, data/scenarios/ch47.txt, capture line
  there): 6081/6081 over 1041 dumps. Gotcha: ch47.json's `landingZones` are world data: dump it on
  1000/12345 (tools/truth-run.sh defaults to `SEED=1`; a seed-1 dump broke both ch47 checks at
  dump 21 `_aimDirection`). Riders by local pose (1 cm), the crate's rest pose to 25 cm.

## Bradley

Road-driving `BradleyAPC` (`events/bradley/`): see docs/server/BRADLEY.md.

## F15

`events/f15.rs`: the `event_f15e` jet (its schedule is `EventScheduleWipeOffset`, so only
`eventschedule.triggerevent` spawns it on ours). Kinematic, on the fixed step: altitude lerped
toward the mean of six heights ahead, a turn toward the patrol point (its own `CH47PathFinder`,
`ch47::path`) unless `blockTurningFor` holds the heading, Reserved1/2 = turning right/left, 150
m/s along the stored rotation's forward. `RetireToSunset` (600 s, or `rsf.call`) heads to
(10000, 10000); past 4900 m `DelayedDestroy` kills it. The rotation is stored once (re-storing
moves an ulp). Missiles (`nextMissileTime`) are never fired by vanilla's server.

## Halloween hunt (`hunt/`)

`event_halloween` (every 24–36 h) spawns `HalloweenHunt` (an `EggHuntEvent`) at the origin; prefab
data = truth entities.json raw fields (warmup 15 s, warn 20 s, `HuntablePrefab`, `placementAwards`).
- `ServerInit`: a previous `serverEvent` killed; `SpawnInitialEggs` runs to its first yield inside
  `SpawnEggs` (rand site), drawing 4–5 points per visible active player (`onUnitSphere` flattened,
  15–25 m); the 105 m casts (mask 10551297, else `GetHeight`) and the spawns follow next frame,
  Disabled until `StartEvent`. Each `CollectableEasterEgg.ServerInit` draws one of Reserved1–3.
- `RPC_StartPickUp`/`RPC_PickUp` (IsVisible 3): 0.8–2 s apart on realtime unless an `EasterBasket`
  is held; an active hunt scores (`DoNetworkUpdate` 2 s later), gives `itemToGive` and spawns 1–2
  more in a 90° cone ahead (cast from 100 m), ≤ 25 per player.
- `Update`: Reserved1 20 s before the end; at 180 s Reserved2, eggs killed, the winners
  broadcast/told, awards (PickedUp), `Cooldown` kill 10 s later. Hunt invokes (StartEvent, DoNetworkUpdate, Cooldown) run on lockstep's
  handler (det A/B scenario `hunt-timers`: 4/4 adds match), else late on ours' clock.
- Gaps: `eggVision` and `isInvisible` read as 0/false; the coroutine's 1.5 ms frame budget is not
  modelled (all casts in one frame); `List.Sort` ties past 16 hunters.
- Check: regress `events27-halloween` (botfarm repro `data/repro/halloween.txt`, bigmap): 0/33
  actions differ, every candy mapped, the end messages equal. Its rand sites are new in tools/tap
  (`EggHuntEvent.*`, `CollectableEasterEgg.ServerInit`).

## Travelling vendor (`vendor.rs`)

`TravellingVendorEvent.RunEvent` needs a main road (path `hierarchy` 0) and a ring road among them
(ends equal): only `GenerateRoadRing` makes main roads, from its `MinWorldSize`. Neither test world
has one (1000/12345: Road 0 hierarchy 1, Road 1 hierarchy 2; 2000/2026: 1 and 2 only), so vanilla
never spawns the vendor there; ours ports the gate, `SpawnTravellingVendorForEvent` up to the ring
lookup and `travellingvendor.startevent`. The vehicle (WheelCollider drive, pullovers, patrons,
`BuildingCheck`, lifetime) waits for a ring-road world (truth, physics and building bakes for it).
Parity plan then: pin the rigid body's pose/velocity per fixed step from probe records as the CH47
does (`ch47/pins.rs`); port `ProcessState`, pullover queries, `FetchTargets`, obstacle sweeps,
indicators and the invokes on top; capture with bots (patrons need real connections).

## Puzzles (`spawn_group/puzzle*.rs`, `deployable/electric/card_reader.rs`)

- `PuzzleReset` on a generator: truth spawngroups.json `puzzles[]` (`$origin` = playerDetectionOrigin,
  `$resetWorld` = resetPositions in world space; tools/truth SpawnGroupDump). `ResetTick` every
  10 s (randomized 0.5): unlooted pause (`HasBeenLooted` on loot containers, NPC groups), radiation
  reset (enter, then 120 s empty), AIZ sleep or no players in radius. `DoReset`: sleepers killed,
  `ResetIOEntRecursive` from the carrier and the IO roots at reset positions (Vis 0.5 m), dangling
  kill, groups cleared, respawn 1 s later, `OnPuzzleReset` (boats, radiation spheres, the oil rig
  world notification: oilrig_1 Large, oilrig_2 Small). `ForcePuzzleReset` at boot skips alerts.
  Console: `debug.puzzlereset [m]`, the six `server.monumentpuzzle*` / `debug.puzzle*` convars.
- Groups in `GetSpawnGroups` order: the dump's overlap order (one boot's broadphase), except at a
  det start, where tools/tap SpawnOrder sorts the list by `InvokeOrder.Where` ordinal and ours
  does too (`puzzle::det_group_order`; probed on npcw1's rerun out/npc34/vsg, f160 respawns in
  path order). Vanilla's uids follow it. Each spawn
  carries a `SpawnPointInstance` (`spawn_group/members.rs`): retired when it dies (out of the
  group, its generic point free again); a generic point's `spawnEffect` runs on spawn (the
  barricade's `barricade_spawn`). Outside lockstep `RespawnGroups` is an `Invoke::Event` on the
  carrier.
- Windows: a live save holds no `SpawnPointInstance`s, so `install_tickers` adopts the window's
  entities of a group prefab standing at a point (`members::adopt_window`; moved mobile spawns
  are missed). A ported spawn takes the delayed pin of vanilla's same spawn (`populate::claim`):
  its uid, contents after it, the pin dropped.
- Reset counters (`resetTimeElapsed` …) are not saved: a window's reset starts them at 0 where
  vanilla's ran since boot. Windows run no `ResetTick` (it is a start-list invoke: lockstep only),
  so the repros reset by command.
- Pre-reset radiation (`puzzle_rad.rs`, `SetRadiusRadiationAmount`): in the last
  `monumentPuzzleResetRadiationPreResetTime` (or 0.95 under the override) a
  `twotierradiationsphere` (truth radiation.json `prefabs`: Inner falloff 1, Outer 0.5, LOW) sits
  at the origin, inner radius `playerDetectionRadius`, outer `ScaleRadiusByConVar`; levels
  n × 3 / n × 10, armor bypassed, local height floors; at n = 1 players (NPCs too) in the inner
  sphere take 25 Radiation unprotected; each tick's human players in either get the
  `monument.blocked.warning` toast. Contents = Vis.Entities on the player layer. Doses through
  `metabolism::radiation::OwnedZones`. 1000/12345 has one such reset (harbor_2, radius 7).
  Lockstep check `puzzle_radiation_matches_vanilla` (data/scenarios/puzzle-radiation.txt,
  capture out/ev31/puzrad3 with `RSF_DET_INVOKES`; `rsf.tag g ElectricGenerator x y z` = nearest,
  `rsf.set` on the PuzzleReset timer, a `PuzzleReset` dump line while counting): 197/197.
  `ResetTick`'s jitter is keyed by `census::place_id` of its place on both sides (`puzzle::tick_id`;
  vanilla logs id 0 for every one, generator-borne too, and the census skips its owner inference
  for `PuzzleReset` lines). Toasts
  aren't visible (no connection); the repro (data/repro/puzzle-radiation.txt) shows vanilla's
  one toast, and windows don't tick.
- `CardReader.ServerCardSwiped`: powered, ≤ 1 m 2D, not busy/on; swipe effect, then GrantCard (card
  level = `ItemModKeycard.accessLevel`, 1 condition) or FailCard 0.5 s later; effects at `audioPos`.
- Repro: data/repro/keycard.txt (fuse, switch, swipe, `debug.puzzlereset 10`); regress
  `events28-keycard` 0/26.

## Deep sea (`deep_sea*.rs`)

- Closed: `deep_sea.rs` (ServerTick countdown, sync vars), `deep_sea_portals.rs` (entrance portals).
- Opening (`deep_sea_open.rs`, `deepsea.open` or the countdown at 0): `GeneratePortalDirections`
  (one draw; the tap patches it for the census, `ListEx.GetRandom<T>` isn't patchable), Busy,
  timers, then `GenerateContentAsync` as a coroutine resumed mid-frame every
  `entities_spawninterval` (5 s): per kind a `GetShuffledPrefabQueue` (truth deepsea.json refs,
  tools/truth DeepSeaDump) and the grid scatter (`deep_sea_scatter.rs`); each root spawned with
  its stored `Euler(0, yaw, 0)` and children; RHIB groups through `spawn_group::boat` (PT boat
  first). The census keys both of a callback's draws (`GetRandom` + yaw) by the callback.
- Spawners (`deep_sea_spawners.rs`; truth deepsea.json `spawners`: each island's / ghost ship's
  `GetComponentsInChildren<SpawnGroup>`, not spawngroups.json's scene scan): `TriggerSpawnGroups`
  per spawner (islands, then ghost ships), each group's `Spawn()` then 0.15 s, an island's
  `TriggerDwellingSpawnGroups` (Fill + a frame per dwelling group), 5 s per spawner; respawn
  variants and already-spawned initial groups skipped. A ghost ship is a JunkPile without
  StartTimeout. SpaceCheckingSpawnPoint's bounds check is ported (`spawn_group::spawn`).
- `GenerateIslandNavMeshes`: one frame per island; `UpdateNavMeshAndWait` (`deep_sea_nav.rs`)
  adds the island's `IndependantNavmesh` outside the default navmesh (size = MonumentNavMesh
  `GetBounds().size`, deepsea.json `islandNavMeshes`) to the tile builder
  (`npc::navbuild::runtime`, AI.md § Independent navmeshes); `NPCSpawner.WaitingForNavMesh` reads
  its `IsBuilt` (`Invoke(LateSpawn, 10)`, then every 5 s), elsewhere `FindNavmeshAtPosition`'s.
  Without live navigation (`rsf.npc.live`) an island's is ready at once. 26139947's islands
  carry no NPCs (no NPCSpawner, dwellings spawn none): the deep sea's NPCs are the ghost ships'
  `ScientistNPC2` (Scientist2FSM, unported), on a `buildOnEnable`/`canMove` navmesh built
  synchronously at spawn (AI.md § Independent navmeshes). `RSF_DEEPSEA_NAV=1` runs the cycle
  check with live navigation (33975/33975 on deepsea3, all 24 ghost scientists spawned and paired;
  no vanilla tile record to compare).
- Open (`deep_sea_life.rs`): entrance portal Open, exit portal, billboards (census
  `SpawnDeepSeaBillboards`), the ghost ship crate (`SpawnGhostShipHackableCrate`), Open, the
  open ServerTick (`TimeToWipe`, wipe steps' alarm effects, `Reserved1` and the wipe volume's
  amount for the last 300 s). Close (`deep_sea_close.rs`, `deepsea.close`, or `TimeToWipe` at 0):
  three `KillAllEntitiesAsync` passes, one kill per frame, then `ResetTimeToNextOpening`. Kill
  order (`GetAllDeepSeaEntities`): the Server* lists, then `DeepSeaGroup` (3), then the global and
  limbo groups' members inside the bounds (supply planes and drops), then the grid's layer-5 cells
  in `ForEachGroup` order (cell `y·count + x`). Layer 5 (`entity/visibility`) is the deep sea:
  64 m cells, y from −2000, far radius 10, global group `DeepSeaGroup` instead of MainIsland.
- Deep sea terrain (`deep_sea_terrain.rs`): `TerrainHeightMap.deepSeaHeights` (map `res`² over
  `DeepSeaBounds`) starts at `SeaFloorDepth` (−50) and is reset at the close's end
  (`ClearDeepSeaTerrainData`); an island's ServerInit `Invoke(ApplyBakedDeepSeaVectors, 0)` (cities
  1 s, no heights baked) blits its `BakedShoreVectors` heights (truth deepseaheights.json) keeping
  the higher short. The nav tile builder samples it for tiles centred inside the bounds
  (`CreateSampler(deepSea)`); the manager's InitShared walls and y −50 floor cube are colliders and
  nav sources. Island tiles: 3577/4117 byte-identical to vanilla's v1 geo dumps (out/ev41), the
  rest ulp-level except ghost-ship door bits (TODO). `GetHeight`/`GetNormal(Vector3)` inside the
  bounds sample this layer (`world::HeightMap::height` and rsf-physics `Terrain::height/normal`
  share it: `deep_sea_terrain::publish` is the one writer, rsf_physics::terrain::deep_sea the
  frame); `TerrainWaterMap.GetHeight` there is −50 (the ocean topology still raises the water
  level to 0). Spawn points' `DropToGround` clamps up to it first. TODO: shore data.
  Static `BoatBuildingStation`s (truth `IsStatic`) move to the water surface + 0.57 in ServerInit.
  `attachToParent` groups (NPCSpawner, JunkPileWaterSpawner: ghost ships, dive sites, water junk
  piles) parent each spawn (`SetParent(…, worldPositionStays)`, `children::parenting`): the kill
  list skips them, they die with the ship. A parented NPC's moves keep its local pose
  (`parenting::set_world_pose`) and its parent's group. Vanilla's yields per kind: tap
  `RSF_DET_SPAWNS` (out/ev39/ds39); gaps in the handover (§ fix-events39).
  Under lockstep `ServerTick` runs from the start list (the tap's boot phase).
- Signal computers (`events/excavator_signal.rs`, `ExcavatorSignalComputer`; deepsea.json
  `excavatorSignalComputers`, drop points in prefab space): the islands' `DeepSeaSignalComputer`
  needs no power (Reserved8 at ServerInit, start charge `Range(0.1, 0.4) × 600`), `ChargeThink`
  every 1 s on lockstep's `Time.time` (`determinism::start::time`; `SimTime` is off by an offset and
  drifts the charge an ulp), `RequestSupplies` (one supply) calls a cargo plane to a drop point
  ± 3 m. The dump's group spawn line adds `<flags> <chargePower>` (captures from out/ev34 on).
  `RequestSupplies` / `StopTransmitting`: data/scenarios/deepsea-supplies.txt (`rsf.set sc
  chargePower 599.5`, then `rsf.call sc RequestSupplies`), capture out/ev35/supplies1: 46845/46850 (the close's end).
  ChargeThink and StopTransmitting run on lockstep's handler (`events/lockstep.rs`; det A/B scenario
  `excavator-timers`: 4/4 adds match).
  TODO: notification,
  `NetworkTreesScale`, planter boxes, edge radiation volumes, toasts, `ServerRHIBS`.
- Check `deepsea_cycle_matches_vanilla` (data/scenarios/deepsea-cycle.txt: open, then
  `deepsea.settimetowipe 20` at f4700; capture out/ev32/deepsea3, 7600 frames; the tap dumps every
  group spawn as `<group>[.<inner>] <point>`): 33932/33937 (the close ends early: boat crews and
  their corpses/backpacks, fix-events39, git history of research/events-handover.md). An ore field's points stayed wrong
  (33510) until gatherfarm's census fix for the planters' uncensused draws (`Shared::frame_span`,
  `queue_draws`): the field's `GetSpawnPoint` draws were shifted, not its colliders.
  Also exact on out/ev34/deepsea4 (33624/33624) since spawn groups keep CreateEntity's quaternion
  (`StoredRotation`): its Euler round trip moved a dock dwelling's deck by ulps, so a
  MetalDetectorSource dropped onto it lost every LOS to the ground and died.
- Capture gotcha: vanilla's draws depend on the tap build itself. deepsea3 (tap 621de8fa) has a
  Boar's (Gen2) post-hurt `SampleConnectedPositions` at f3235; a tap whose only change is the
  signal computer's longer dump line moves it to f3251 (out/ev35 ds6/ds7/ds8: rerun, same install,
  bisected). Deterministic per tap binary (likely heap layout: allocation-ordered hashes), so
  neither capture is "more vanilla". Compare captures only from the same tap build.

## Excavator (`deployable/excavator/`)

- `DieselEngine` (`mod.rs`): `EngineSwitch` RPC, slot-0 diesel buys `runningTimePerFuelUnit` s
  (`FixedUpdate`), `UpdateHasFuelFlag` (R3) on consume and loot close, on/off =
  `BroadcastEntityMessage` (20 m, mask 1218652417) to the arm (R8; off stops mining) and the
  signal computer (R8, `excavator_signal::on_engine_message`).
- `ExcavatorArm` (`arm.rs`): `FixedUpdate` swing (throttle eases, yaw = `Lerp(yaw1, yaw2, (sin + 1) / 2)`),
  `BeginMining`/`StopMining`, `ProduceResources` (lockstep `InvokeHandler`, else ours' timer)
  into the output piles found by `Init` (`Vis.Entities` 200 m, mask 512), `RPC_SetResourceTarget`,
  Save/Load (`ioEntity` generic float/int). Fields: truth entities.json (`truth/excavator.rs`).
  Not modelled: the world notification, `ExcavatorServerEffects`, clan score, achievements, a full
  pile's drop (the item is removed).
- World check `excavator_matches_vanilla` (data/scenarios/excavator.txt, out/ev37/exc1, the
  w3500 `RSF_WORLD_*`): engine and arm exact over 74 dumps (fuel time, flags, swing, throttle,
  pending amounts). Vanilla's `Init` finds no pile on this world (piles stay empty, pending
  amounts as ours). Remaining diffs: the piles' restored rotation (1 ulp in y and w) and the
  launch-site AIZ `PuzzleReset` line (BRADLEY.md § Launch site).

## Coverage (vanilla 26139947)

| System | Ours | Check |
|---|---|---|
| `event_airdrop` (CargoPlane, SupplyDrop, SupplySignal) | ported; plane Save/Load (disk) | world check 67/67 |
| `event_helicopter` (PatrolHelicopter) | ported | HELI.md world checks |
| `event_cargoship` + scientists | ported (Load: `save.rs`); cranes, harbor containers, radiation volume not | 19128/19128 |
| `event_cargoheli` (CH47) | ported | 6081/6081 |
| `event_roadbradley` | ported; `WipeTimer` gate never passes (as vanilla here) | BRADLEY.md |
| `event_f15e` | ported; `WipeTimer` gate never passes (as vanilla here) | 438/438 |
| `event_halloween` (HalloweenHunt) | ported | regress `events27-halloween` |
| `event_travellingvendor` | gate only (no ring road on our worlds) | — |
| `EventScheduleWipeOffset` / `WipeTimer` | no instance on our worlds; cron wipe time missing | RCON `wipetimer.printwipe` |
| Easter `EggHuntEvent` (no schedule; spawned by hand) | ported with the hunt | unchecked |
| Oil rig hackable crate | ported | replays |
| Oil rig CH47 reinforcements (`CH47ReinforcementListener`) | ported (`ch47/reinforce.rs`) | 1552/1552 |
| Oil rig RHIBs (`ScientistBoatOilrigManager`, BoatAI) | ported | VEHICLES.md |
| Monument puzzles: `PuzzleReset` | ported (§ Puzzles) with the pre-reset radiation zone (no reset toast: no active reset sets `broadcastResetMessage`) | regress `events28-keycard` 0/26 |
| Keycard doors (`CardReader`, `FuseBox`) / `PressButton` | ported | repro `keycard.txt` |
| `NoPlayersIOReset` | missing: only on `traincaboose.entity`/`.static` (its two light switches, 50 m, 180 s; truth spawngroups.json `noPlayersResets`); ours has no caboose | — |
| Launch site Bradley (`BradleySpawner`) | ported (BRADLEY.md § Launch site); world 3500/12345 in `out/w3500-12345/` | 738/738 |
| Excavator (`ExcavatorArm`, `DieselEngine`; `ExcavatorSignalComputer`) | ported (§ Excavator) | 366/366 |
| MLRS | ported | VEHICLES.md § MLRS |
| Deep sea (`DeepSeaManager`) | open/close cycle and island nav meshes ported (§ Deep sea); `ExcavatorSignalComputer` ported (§ Deep sea); notification, planter boxes missing | 33932/33937 |
| Dive sites | populations ported | heli main check |
| XMas refill, `SantaSleigh`, `AdventCalendar` (`xmas.enabled` off) | missing | — |
| `ConvarTimedPrefabSpawner` (interval 0: off) | missing | — |

## Checks

- Census: multi-draw calls (`Vector3Ex.Range`, `SupplySignal.Explode`, `EventSchedule.Trigger`,
  `insideUnitCircle`/`Sphere`) take each of their draws (`rand::calls`, `shared::take_n`).
- World check (`task events:world`, `tests/event_world.rs`): data/scenarios/airdrop.txt on ours
  as vanilla ran it, each `rsf.dumpev` (`events::dump`, the tap's `ScenarioEvents.cs`) compared:
  planes, falling crates, flags, `isLootable` and loot exact, landed poses to 25 cm.
  Capture (~8 min; the check needs only server.log and det-rand.jsonl, delete the rest):
  `SYSTEM=airdrop FRAMES=12000 RSF_DET_RANDLOG=1 tools/locked.sh vanilla sh tools/vectors-run.sh`.
- Cargo world check (`cargoship_matches_vanilla`): data/scenarios/cargoship.txt (docking test, 2 min
  loot rounds, 5 min event): ship state, crates by local pose and loot, exact; ship NPCs by local
  pose to 1 cm, flags exact (19128/19128). Capture line in the scenario file (~7 min). Drift on a ship
  token: add a `<from>-<to>/1 rsf.dumpev` range around it and recapture.
- F15 world check (`f15_matches_vanilla`, `RSF_F15_WORLD`, default out/ev26/f15a/server.log):
  data/scenarios/f15.txt (two jets, j1 retired at f1700 and killed): 438/438. Capture line in the
  scenario file (~3 min).
- A world check compares only dumps up to its census's end (det-done.json `frames`): past it,
  vanilla's draws are unknown (heli-f3's last wind dumps).
- `data/vector-probes/airdrop.toml` records the calls (no vector state: the world check is the
  oracle).
