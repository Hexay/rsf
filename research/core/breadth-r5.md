# Core handover: Breadth pass round 5

Index and conventions: research/core-handover.md.

Branch `fix-core5` (worktree /srv/agents/work/rf-core5). Task: the census-called methods of no system
(`porttags progress --systems`, row `(none)`), highest calls first.

Start here
- Work list: `out/core5/unported.tsv` = census names with no system minus every name a ledger tag resolves to
  (`task port:ledger -- --report out/core5/ledger.json`, then `python3 -I out/core5/unported.py <ledger> <out>`).
  `out/core5/groups/*.tsv` splits it by type family (`out/core5/groups.py`): games, missions, deploy,
  world, vehicles were ported by sub-agents (merged here; one agent per line from now on, per main);
  `rest` (core types, engine loops) is this branch's own; `skipped` is engine/analytics/other owners.
  Next: the "Not reached" list below, then `rest`.
- Scripts: out/core5/{check.sh <wt> [crates], test.sh <wt> <crate> <filter>, trailers.sh <wt>}; sub-agent rules:
  out/core5/sub-brief.md. Tests: tests/server/unit/core5_ports.rs; rsf-vehicle `pid` tests.

Files (all unwired)
- rsf-vehicle pid.rs (VacuumBreather PidController outputs, PidQuaternionController, QuaternionExtensions).
- world/{terrain_maps_port (ByteMap, TerrainPlacementMap.GetBlocked, short-texel GetHeight01, GetSlope,
  TerrainMap.ForEach, ValidBounds.TestDist/DistToWorldEdge2D, BoundsEx.InnerDistToEdge2D, TutorialIsland
  groups), water_level_port (WaterInfo, GetWaterInfo ×3 over a new `WaterQueries` trait, Factor, InitialValidate,
  BaseEntity.WaterTestFromVolumes), statics_port (Radiation, Underwear.IsFemale, TagComponent, cave layer
  overrides, RecoilProperties)}.rs; entity/{input_state_port, scriptable_port, work_queue_port}.rs;
  autoturret/interference_port.rs; spawn_group/counters_port.rs.
- Tag-only (live code): rsf-antihack path.rs start/end = TickInterpolatorCache.GetStartPoint/GetEndPoint.
- New traits: `world::water_level_port::WaterQueries` (water/terrain height, volumes, collision ignore).
- Sub-agents (merged; worktrees, caches and local branches removed):
  - vehicles (221 fns): rsf-vehicle {mount_misc, fuel_misc, bike, boat_ai, boat, train, crane, air_misc, steering,
    ride_misc, modular_misc}_port.rs; new traits only in those files (RepelEnv, BikeBodyEnv, SplineEnv, …).
    Split by responsibility in fix-unity2 (vehicle_module, inflatable, cargo_ship, magnet, complete_train,
    vehicle_push, bike_stab `_port.rs`).
  - deploy (~410 tags): deployable/small/*_port.rs (bags, beehive, boat station, buried items, coop, shelters,
    vending, vines incl. VineLaunchPoint, junk piles…); rsf-deploy syncvars/ (weaver sync vars of 12 classes).
  - world (282 fns, 51 files): combat hit_info/combat_log/corpse/effect_init, metabolism attribute, decay grade,
    persistent timers, map helper, game mode, monument blocker, powergrid, server projectile, ground watch,
    construction, entity links, resources/dispensers, spawn points; trait `StateStore`.
  - games (299 fns): deployable/games/{pool_*, card_*, darts, spinner}_port.rs (pool physics engine included),
    notify/mission_*_port.rs, events/halloween_dungeon_port.rs, path nodes/AStar (pool_game_state,
    pool_layout split out in fix-unity2).
  - Unity math (fix-unity2): rsf-unity now ports Vector3 Lerp/ClampMagnitude/ProjectOnPlane/SmoothDamp/
    Distance2D, Vector2.Reflect, Mathf.PerlinNoise/SmoothStep, Quaternion RotateTowards/SlerpUnclamped/
    LerpUnclamped, Transform.Rotate, Matrix4x4 TRS/rotation/*/==/MultiplyPoint, BoundsEx.Transform, each
    against MathOracle rows (crates/rsf-unity/tests), plus Vector3 Slerp/SlerpUnclamped (legs call it) and
    Matrix4x4.rotation's singular/mirrored branch: player 0x1889d10 SVD lifted by tools/sse-lift into
    unity/generated/ (0 skipped rows). Shredder pose + Perlin sway: deployable/small/shredder_pose_port.rs
    (unwired). Open: spinner/sky-lantern Transform.Rotate (parent chain / unported FixedUpdate).
    AnimationCurve.Evaluate (rsf-ai root_motion, rsf-server deep_sea_sync) is blocked on data: each prefab
    curve's keyframes (time, value, in/out tangent, in/out weight, weightedMode) and pre/post WrapMode, from
    the asset dump; then port the native evaluator (Hermite + weighted Bezier) against oracle rows.
- Untaggable: AStarNodeComparer's explicit `IComparer<AStarNode>.Compare` (porttags can't spell it), JunkPile
  coroutine `get_Current`.
- Not reached: Blackjack + card round flow, Pooltable spline/mountable, Drone.FixedUpdate, RecyclerConfig,
  ShopFront, PagerEntity, MiningQuarry, CargoShipContainer, ~30 one-method deploy types (locks, ovens,
  growables), LootSpawn, EnvironmentVolume*, BaseMission.PositionGenerator.

Not ported (why)
- BasePlayer/BaseEntity/BaseNetworkable accessors and pipeline (get_eyes/inventory/playerCollider, ToPlayer,
  ServerUpdateParallel, SendEntitySnapshots, ToStream/Save chain, occlusion lists): ECS components/live
  network paths; tag in the exact pass (see research/core/core-tail.md).
- Live, untagged (exact pass: tag): NetworkVisibilityGrid.Layer.PositionToGrid/GridToPosition =
  entity/visibility.rs `Layer` (private).
- Engine: TerrainTexturing, OceanSimulation, Pre/PostUpdateHook, ServerMgr loops, TriggerParent jobs,
  GamePhysics batches, WaterCollision, MapImageRenderer, FIMSpace, MarchingCubes, analytics/EAC/profiling.
- DeepSeaManager.IsInsidePortal/IsInsideAnyPortal: `Bounds.Contains` and portal bounds not modelled.
