# Bradley APC

`BradleyAPC` port, `crates/rsf-server/src/events/bradley/`. Data: truth `bradley.json` (tools/truth `BradleyDump.cs`:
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
  `AvoidObstacles`) → `DoPhysicsMove` → `DoWeapons` → `DoHealing`. Then, every frame, the
  colliders at the body's stepped pose and the transform at its interpolated one.
- `hull.rs`: the turret convex re-placed under `mainTurret`'s current yaw after each pose pin.
- `turret.rs`: `DoWeaponAiming`, `LateUpdate` (`RotateTowards`, the top turret `Lerp`, three
  `AimWeaponAt`). `RotateTowards` is native: `math::unity::native_vec`, transcribed from
  UnityPlayer.so.
- `targets.rs`: `UpdateTargetList`, `UpdateTargetVisibilities`, `VisibilityTest`, priority sort,
  `AddOrUpdateTarget`.
- `guns.rs`: `FireGun` (coax and top turret: cone, `TraceAll`, `ApplyDamage`) and `FireGunTest`
  (the cannon shell through `weapons::launcher::launch`).
- `death.rs`: `Hurt`, `OnAttacked`, `OnHealthChanged` flags, `DoHealing`, `BuildingCheck`, and
  `OnDied` (gibs via `heli::wreck::create_gibs_from`, fireballs, locked crates).
- `scientists.rs`: `TrySpawnScientists` (from `OnAttacked`; spawn groups by health fraction plus
  remounted prefabs), `CanDeployScientists` (ground ray from each hull spawn point, navmesh
  sample), `UpdateDeployed`/`UpdateMountScientists` before `DoSimpleAI` (which clears the path
  while deployed or mounting), `OnScientistMounted`, `KillSpawnedScientists` (design 1).
  Data = bradley.json `scientists` (spawn groups, hull-local spawn points, the AIRoot zone).
- `deploy.rs`: the `DeployScientists` and `RecallSpawnedScientists` coroutines (`mid_frame` =
  `WaitForSeconds`, `end_of_frame` = `WaitForEndOfFrame`), `SpawnScientist` (sets the AIRoot
  zone as `VirtualInfoZone` and `MovementTickStartDelay = 0` through `npc::brain::overrides`
  before the brain attaches), `InitScientist`.
  Smoke = `events::smoke_grenade`. The NPC brain half is `npc::brain::events_api`.
- `pins.rs`: see § Pins.
- `dump.rs`: the `rsf.dumpev` tokens. The tap side is `ScenarioBradley.cs`.

## Pins

The WheelCollider drive is PhysX. Probe records pin it (data/vector-probes/bradley.toml):

- `BradleyAPC.FixedUpdate` gives pose and velocity before each step. The record after it is the
  step's physics.
- `BradleyAPC.LateUpdate` gives the frame's interpolated pose (the body interpolates). Unity
  applies interpolation before `Update`, so ours writes it in the pre-Update stage. `Update`,
  the invokes and `LateUpdate` all see it. Record 0 is the spawn frame. The frame that kills the hull
  has no record: `OnDied` computes its pose (`pins::death_pose`).
- PhysX queries (AntiHack, bullets, C4) meet the body where the last step left it, ahead of the
  transform: the colliders stand at the next `FixedUpdate` record (`take_body`; by record time in a
  replay, whose step grid has another phase).

A world check reads them from the capture's probe.jsonl; a replay from `rsf.pins` `bradley`
(the window's records). Without probe records, the hull keeps the last pinned pose: it never
moves, so whatever vanilla threw at or shot into it misses in ours.

## World checks (`task bradley:world`)

| Test | Scenario | Capture | Score |
|---|---|---|---|
| `bradley_matches_vanilla` | data/scenarios/bradley.txt | out/events11/bradley1 | 2065/2065 over 295 dumps |
| `bradley_guns_matches_vanilla` | data/scenarios/bradley-guns.txt | out/events11/guns2 | 429/429 over 195 dumps |
| `bradley_road_matches_vanilla` | data/scenarios/bradley-road.txt | out/events13/road2 | 880/880 over 220 dumps |
| `bradley_crew_matches_vanilla` | data/scenarios/bradley-crew.txt | out/vectors/crew34 | live brains; see below |

- **bradley.txt**: patrol, then a kill by `rsf.hit … Explosion` with gibs, fireballs and crates.
- **bradley-guns.txt**: the target list, coax, cannon shells, and the top turret on a second
  player.
- **bradley-road.txt**: `eventschedule.triggerevent event_roadbradley` (two Bradleys) plus two
  spawned head-on, so `AvoidObstacles` fires. The m2 save's pedal bike (#2543) on that road is
  killed first: b4 shoves it aside in vanilla (PhysX), ours keeps it in place, where it hid b4's
  hull from #2's trace (the old road1 capture: 875/880).
- **bradley-crew.txt** (live NPC brains, navmesh, staged bradley.json via `RSF_BRADLEY_JSON`): the
  `crew=` token (mounting, deployed, deploying, active, remount list, spawned groups; only once any
  is set, so older captures stay comparable). The first deploy (smoke, two scientists, spawn
  timing) matches. Vanilla's scientists kill p1 before the second hit (no initiator, no second
  deploy); ours do not, so ours deploys group 2 and diverges from there: NPC combat parity
  (docs/server/NPCS.md), not the APC. Score 637/637 (2026-11-18, crew34; research/npc-handover.md
  § fix-npc31; road-spawned scientists are "Animal" agents: Unity-braking radius 1.0). crew34's
  census names the NPC of each brain draw and brain invoke (the world's tunnel dwellers think and
  draw timers ours doesn't run); its dumps wait for the frame's thinks (`events::dump::AfterThinks`,
  the tap's ServerMgr.Update postfix). crew1 (no owners) stays at 636/637. The coax now matches: the tree
  that blocked ours' `VisibilityTest` one tick early (m2 save's american_beech_b, net id 2340)
  had the prefab scale 1, vanilla's decor scale is 0.7666 (`populate::apply_restored_scale`, run
  at boot without spawn populations, seeded by the real map's World.Seed). First diff now: p1's
  health at dump 25 (frame 225), when ours draws a `ScientistNPC.EquipWeapon` vanilla doesn't.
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

## Launch site

`bradley/spawner.rs`: `BradleySpawner` from truth bradley.json `launchSite` (tools/truth BradleyDump:
the spawner's fields and its `BasePath` in world space: nodes with `linked` indices, interest
zones, speed zones' OBB inputs; null on worlds without a launch site). `Start` → `DelayedStart`
(3 s, `initialSpawn`) → `CheckIfRespawnNeeded` every 5 s → `ScheduleRespawn`
(`bradley.respawndelayminutes` ± `respawndelayvariance` minutes) → `SpawnBradley` at a random
interest zone, `RoadSpawned` off (its scientists' `SpawnOverride`), the path installed as a
`RuntimePath` with `base` set (`BasePath.GetRandomInterestNodeAwayFrom` rand site) and speed
zones (`BradleyAPC` caps speed by `WorldSpaceBounds().Contains`, `drive.rs`). The timers run in
`InvokeHandler.LateUpdate`'s slot (`schedule::invokes::run_late_invokes`) on lockstep's `Time.time`
(`Start` on the first frame: vanilla spawns at f96, the census `BradleySpawner.SpawnBradley` draw).
Its dues are f32 sums and `CheckIfRespawnNeeded` reschedules as `InvokeHandler.DoTick`.
World check `launch_site_matches_vanilla` (data/scenarios/launch-site.txt, out/ev37/launch2, the
world's `RSF_WORLD_*` env): 738/738 over 124 dumps. A Bradley spawned in the
LateUpdate slot gets its first `LateUpdate` the next frame, so its pins' LateUpdate record 0 is
that frame's (`pins.rs`; the old 3e-2 `pos.y` was one record late). The tap's `interest=` reads
`interestNodes` (RuntimePath only). Remaining diffs, not the APC: the excavator piles' restored
rotation (EVENTS.md § Excavator) and an AIZ `PuzzleReset` (owner 5245,
`CheckSleepingAIZForPlayers`): vanilla re-runs `PuzzleReset.Start` → `ResetTimer` for every reset
at f128 (85 draws here, 13 on 1000/12345), and from f164 on vanilla's line reads
`hasPlayerEnteredRange` true, elapsed 10 (likely its AIZ-awake check); ours models no f128
restart and never prints the line (no radiation `ResetTick` ran in ours' first 260 frames). Not
diagnosed further: the puzzles line's.

## Gaps

- Scientists' AIRoot zone (`bradley/zone.rs`): every point counts as active (the dump reads
  `activeInHierarchy` under the inactive AIRoot); `SetMovePointTerrainYOnEnable` is not ported.
  Without a navmesh `CanDeployScientists`' sample passes. Spawn points are posed as
  `pos + rot·local` (managed math, not `Transform.TransformPoint`).
- The scheduled `RoadBradleys` run is wipe-offset gated: `EventScheduleWipeOffset` needs
  `WipeTimer.serverinstance`, which no test map places, so ours skips it (`events/schedule.rs`);
  `eventschedule.triggerevent` runs it.
- The opposite-direction branch of `RotateTowards` is Unity's reference source, not checked
  against the disassembly.
