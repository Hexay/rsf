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
  helicopter (docs/server/HELI.md), the cargo ship; CH47 logs "not ported") runs: the target
  spawned at the origin (its `TriggeredEventSpawn` first: `events::triggered_event_spawn`), `Client_DoWorldNotification`
  to active, connected, awake players when `shouldBroadcastSpawn`. `EventScheduleWipeOffset`
  (F15, road Bradleys) is skipped (it runs only near a wipe). `server.events` off stops them all.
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
- Not ported: the scientists (14 prefab `NPCSpawner`s per layout, `SpawnInitial` at 1 s, dropped
  onto the hull and parented by its `TriggerParent`s: needs the ship's colliders), cranes and
  harbor containers, `HarborProximityManager`, `BuildingCheck`, the radiation volume.

## Scope: CH47, Bradley

- CH47 (`CH47HelicopterAIController` over `BaseHelicopter`): flight is Rigidbody forces and
  torques (`AddForce`/`AddRelativeTorque`, hover force) through PhysX, so poses are not exactly
  portable without dynamics. Exact: the `CH47AIBrain` states and decisions, the drop/landing
  choices, the crate drop; one RNG site. Next after cargo, decision layer first.
- Bradley (`BradleyAPC`, 2.3k lines): WheelCollider drive (PhysX vehicle), path from `BasePath` /
  navmesh, 9 RNG sites (targeting, firing spread). Exact: path choice, targeting and fire
  decisions; motion needs WheelCollider. Last.

## Checks

- Census: multi-draw calls (`Vector3Ex.Range`, `SupplySignal.Explode`, `EventSchedule.Trigger`)
  take each of their draws (`rand::calls`, `shared::take_n`).
- World check (`task events:world`, `tests/event_world.rs`): data/scenarios/airdrop.txt on ours
  as vanilla ran it, each `rsf.dumpev` (`events::dump`, the tap's `ScenarioEvents.cs`) compared:
  planes, falling crates, flags, `isLootable` and loot exact, landed poses to 25 cm.
  Capture (~8 min; the check needs only server.log and det-rand.jsonl, delete the rest):
  `SYSTEM=airdrop FRAMES=12000 RSF_DET_RANDLOG=1 tools/locked.sh vanilla sh tools/vectors-run.sh`.
- Cargo world check (`cargoship_matches_vanilla`): data/scenarios/cargoship.txt (docking test, 2 min
  loot rounds, 5 min event): ship state, crates by local pose and loot, exact; vanilla's ship NPCs
  are left out of `children=`. Capture line in the scenario file (~7 min). Drift on a ship
  token: add a `<from>-<to>/1 rsf.dumpev` range around it and recapture.
- `data/vector-probes/airdrop.toml` records the calls (no vector state: the world check is the
  oracle).
