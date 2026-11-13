# Bradley APC

`BradleyAPC` port, `crates/rsf-server/src/events/bradley/`. Recon, method map and vanilla line
numbers: research/bradley-recon.md. Data: truth `bradley.json` (tools/truth `BradleyDump.cs`:
fields, transform chains of the turret parts and muzzles, bounds, body, gibs, shell prefabs).

## Modules

- `road.rs`: `TerrainMeta.Path.Roads` (`.map` paths whose name contains "Road"), the admin command
  `bradleyapc.spawnroadbradley <pos> <dir>`, and `SpawnRoadDrivingBradley` (nearest road →
  `RuntimePath`, interest-node draws), and `RoadBradleys.RunEvent` (event `event_roadbradley`:
  `ceil(size/1000)·2` Bradleys minus live ones, random road and point each).
- `path.rs`: `RuntimePath` (links in insertion order), `GetRandomInterestNodeAwayFrom`, A*
  (`AStarPath`, unstable `List.Sort` via `math::dotnet_sort`), engagement paths.
- `movement.rs`: `UpdateMovement_Patrol` / `_Hunt`, `AdvancePathMovement`, `PathDirection`.
- `drive.rs`: `FixedUpdate` on the 1/16 s grid, in net id order. Every hull first takes its pinned
  body pose (so `AvoidObstacles` sees the others where PhysX has them), then `DoSimpleAI` (with
  `AvoidObstacles`) → `DoPhysicsMove` → `DoWeapons` → `DoHealing`. Then, every frame, the hull's
  interpolated pose.
- `turret.rs`: `DoWeaponAiming`, `LateUpdate` (`RotateTowards`, the top turret `Lerp`, three
  `AimWeaponAt`). `RotateTowards` is native: `math::unity::native_vec`, transcribed from
  UnityPlayer.so.
- `targets.rs`: `UpdateTargetList`, `UpdateTargetVisibilities`, `VisibilityTest`, priority sort,
  `AddOrUpdateTarget`.
- `guns.rs`: `FireGun` (coax and top turret: cone, `TraceAll`, `ApplyDamage`) and `FireGunTest`
  (the cannon shell through `weapons::launcher::launch`).
- `death.rs`: `Hurt`, `OnAttacked`, `OnHealthChanged` flags, `DoHealing`, `BuildingCheck`, and
  `OnDied` (gibs via `heli::wreck::create_gibs_from`, fireballs, locked crates).
- `pins.rs`: see § Pins.
- `dump.rs`: the `rsf.dumpev` tokens. The tap side is `ScenarioBradley.cs`.

## Pins

The WheelCollider drive is PhysX. Probe records pin it (data/vector-probes/bradley.toml):

- `BradleyAPC.FixedUpdate` gives pose and velocity before each step. The record after it is the
  step's physics.
- `BradleyAPC.LateUpdate` gives the frame's interpolated pose (the body interpolates). Unity
  applies interpolation before `Update`, so ours writes it in the pre-Update stage. `Update`,
  the invokes and `LateUpdate` all see it. Record 0 is the spawn frame.

Without probe records, the hull keeps the last pinned pose.

## World checks (`task bradley:world`)

| Test | Scenario | Capture | Score |
|---|---|---|---|
| `bradley_matches_vanilla` | data/scenarios/bradley.txt | out/events11/bradley1 | 2065/2065 over 295 dumps |
| `bradley_guns_matches_vanilla` | data/scenarios/bradley-guns.txt | out/events11/guns2 | 429/429 over 195 dumps |
| `bradley_road_matches_vanilla` | data/scenarios/bradley-road.txt | out/events12/road1 | 875/880 over 220 dumps |

- **bradley.txt**: patrol, then a kill by `rsf.hit … Explosion` with gibs, fireballs and crates.
- **bradley-guns.txt**: the target list, coax, cannon shells, and the top turret on a second
  player.
- **bradley-road.txt**: `eventschedule.triggerevent event_roadbradley` (two Bradleys) plus two
  spawned head-on, so `AvoidObstacles` fires. The 5 diffs are dumps 74–77 (t≈21): ours' trace
  from #2 misses #4's hull for two steps where vanilla's hits (convex sweep or pose, unresolved).
- Capture lines are in the scenario files. Guns needs `RSF_DET_INVOKES`: vanilla runs
  `UpdateTargetVisibilities` before `UpdateTargetList` in the list (swap-removes), and that sets
  the new target's `lastSeenPosition`.
- The event world harness maps scenario tags to vanilla net ids (`census::VanillaIds`) for invoke
  order and jitter keys.

## Gotchas

- `insideUnitCircle` is two census draws and `insideUnitSphere` is three. When the coax and the
  cannon fire in the same frame, they must not share a draw (`rand::inside_unit_circle`).
- `throttle = (0.1f + …)`: the literal is f32, widened (`wide(0.1)`), not f64 `0.1`.
- `pathLooping` starts true (prefab value). Paths built by the AI set it false.
- `AvoidObstacles` is `SphereCastNonAlloc`: a collider the sphere starts in is a hit at distance 0,
  point from `ClosestPointOnBounds`; ours checks that by overlap first (`drive.rs`).
- `TargetInfo.EnterPool` does not reset `damageReceivedFrom`, so a pooled target carries stale
  damage. This is not modelled (single Bradley).

## Gaps

- Scientist deployment (`TrySpawnScientists`, mount/deploy states). The scenarios attack from
  beyond 50 m.
- The scheduled `RoadBradleys` run is wipe-offset gated: `EventScheduleWipeOffset` needs
  `WipeTimer.serverinstance`, which no test map places, so ours skips it (`events/schedule.rs`);
  `eventschedule.triggerevent` runs it. `BradleySpawner` (launch site) is not on any test map.
- The opposite-direction branch of `RotateTowards` is Unity's reference source, not checked
  against the disassembly.
