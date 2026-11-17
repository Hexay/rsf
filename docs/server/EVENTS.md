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
  (F15, road Bradleys) is skipped: it needs `WipeTimer.serverinstance`, not placed on our maps. `server.events` off stops them all.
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
spawn chains, the hull's water line, layouts and crate prefabs.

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
- Not ported: cranes and harbor containers, `HarborProximityManager`, `BuildingCheck`, the
  radiation volume.

## CH47

`events/ch47/`. Data = truth `ch47.json` (tools/truth `Ch47Dump.cs`: drop and landing zones of the
world it ran on, dismount points, seat anchor chains, the dropped crate's body) + the prefab's raw
fields (entities.json).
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
- World check `ch47_matches_vanilla` (`out/events9/ch47a`, data/scenarios/ch47.txt, capture line
  there): 6081/6081 over 1041 dumps. Riders by local pose (1 cm), the crate's rest pose to 25 cm.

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
