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
  helicopter (docs/server/HELI.md); CH47, cargo ship log "not ported") runs: the target spawned at the origin, `Client_DoWorldNotification`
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

## Checks

- Census: multi-draw calls (`Vector3Ex.Range`, `SupplySignal.Explode`, `EventSchedule.Trigger`)
  take each of their draws (`rand::calls`, `shared::take_n`).
- World check (`task events:world`, `tests/event_world.rs`): data/scenarios/airdrop.txt on ours
  as vanilla ran it, each `rsf.dumpev` (`events::dump`, the tap's `ScenarioEvents.cs`) compared:
  planes, falling crates, flags, `isLootable` and loot exact, landed poses to 25 cm.
  Capture (~8 min; the check needs only server.log and det-rand.jsonl, delete the rest):
  `SYSTEM=airdrop FRAMES=12000 RSF_DET_RANDLOG=1 tools/locked.sh vanilla sh tools/vectors-run.sh`.
- `data/vector-probes/airdrop.toml` records the calls (no vector state: the world check is the
  oracle).
