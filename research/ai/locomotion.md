# Gen2 animal locomotion: how far it ports exactly (build 26139947)

Recon, 2026-11-12. Decompile root `D = out/decomp/26139947/src/Assembly-CSharp/` (read-only,
paraphrased). Line refs are `file:line` under D.

## Verdict

Unity's navmesh is not used. `AI.useUnityNavmesh` is false by default (`ConVar/AI.cs:274`, only
set by `-useOldNavmesh`), and every `UnityEngine.AI.NavMesh.*` / `NavMeshAgent` call in the Gen2 code
sits behind that flag. The live path is Facepunch's own Recast/Detour fork in
**`RustDedicated_Data/Plugins/libRustNative.so`** (P/Invoke, `Rust.Ai.Gen2.Nav/RecastWrapper.cs`).
The library has a plain C ABI and links only libc, libm and libstdc++. Vanilla saves the navmesh beside
the `.sav` as `<save>.navmesh`.

Probe (`ctypes`, outside Unity, scratch script): `LoadNavMesh` on
`rust-builds/26139947-phase/server/rsf-botfarm/proceduralmap.2000.2026.289.navmesh` (35 MB)
loaded 14,210 tiles in 0.13 s; `SamplePosition` and `FindPath` returned sane paths. Status codes
are Detour's: `0x40000000` = success, `|0x40` = partial, `|0x20` = out of nodes.

So navmesh queries can be **exact by calling vanilla's own binary on vanilla's own saved
navmesh**. This follows the rsf-assets rule: read from the player's install, never ship it. We
neither reimplement Detour nor rebake. Steering and speed integration are managed C# and port
directly. Two pieces of that integration need RE: the Burst-compiled batch path and
`AnimationCurve.Evaluate` for root motion. The hard part is the **inputs**: the frame `Time.deltaTime`
sequence, the FSM wall-clock budget, and when async tile rebuilds land.

## 1. Who moves the agent

`RustNavMeshAgent` (`Rust.Ai.Gen2/RustNavMeshAgent.cs`, 3,086 lines) holds a native Detour
`dtPathCorridor` (`corridor` IntPtr) and does its steering in C#.

Tick order in `ServerMgr.Update` (ServerMgr.cs:1238–1332), once per frame:
`RustNavigation.Tick` (save polling, tile landing) → NpcManagers → `FSMComponent.defaultWorkQueue
.RunList(AI.fsm_frametime = 1 ms)` (ServerMgr.cs:1283; senses, FSM, bark, NPCNetworking) →
CritterAnimalFSM → SwimmingNPC → `RustNavMeshAgent.TickEnabledComponents`.

`TickEnabledComponents` (:1534):
- `dt = Time.deltaTime`, the variable frame dt, not a fixed step;
- it walks `enabledComponents` backwards (a ListHashSet, so the order depends on insertion and
  removal);
- it calls `Tick(dt)` on each agent, then `FlushTransformBatch`.

`Tick` (:1573):
- rotation override, or a scientist's eye direction: `Quaternion.RotateTowards` with
  `angularSpeed·dt`;
- no path, paused or stopped: `currentSpeed = Mathf.SmoothDamp(..., smoothDeltaTime·10)` and
  return (:1619);
- tile version changed: `CorridorIsValid`; if invalid, replan with `FindPath` from `currentPolyRef`,
  else `ResetPath` (:1641–1660);
- `RefreshCorners` → `CorridorFindCorners`. `corners[0]` is the steering target, and the remaining
  distance is summed along the corners. At the end corner with remaining ≤ `RestingDistance`,
  `ResetPath` (:1666–1676);
- steering (`!letUnityMoveAgentIfPossible && canSteer`) queues an optimize toward `corners[1]`.
  This feeds `CorridorOptimizeAndMove`, range 20.
- move, by one of two paths:
  - **batched** (`TryQueuePathFollowing` :2383): taken when `AI.batch_navmesh_pathfollowing` is on
    and the agent has none of canOpenDoors, canSwim, an independent navmesh, a direction override,
    or the scientist flag. That covers most animals. A Burst `IJobParallelForTransform`
    (`MovementTransformJob`, :147) runs `CalculatePathFollowing` (:2493), which does the speed
    `Advance`, a step toward the waypoint, deviation, `RotateTowardsFlat`, and then the native
    `CorridorMoveWithQuery`. It writes `TransformAccess.position/rotation` (rotation via
    `math.slerp`, capped at `angularSpeed·dt`).
  - **unbatched**: the same math in Mono (`AdjustCurrentSpeedFromDesiredSpeed` →
    `PathFollowingSpeed.Advance` :45; `AdjustMovementForSteering` :2663; `MoveInternal` :2043 →
    `CorridorMove` or `CorridorOptimizeAndMove`), then `SyncWorldPosWithNavPos` (:2155), which sets
    `transform.position = nav + up·baseOffset` (or the swimming position) and
    `LookRotation(delta)`.
- If `moved == 0` or a corridor move fails while following, `ResetPath`.

Speeds (`Speeds` enum: Sneak, Walk, Jog, Run, Sprint, FullSprint):
- per-prefab floats, defaults 0.6, 0.89, 2.45, 4.4, 6 and 9 (:342–352);
- `GetSpeedForGait` (:2610);
- `PenalisedGait` = gait − gaitPenalty, clamped to [minimumGait, 5];
- `SetSpeedRatio` = `FloorToInt(Lerp(min, max, ratio))`;
- `Advance` (:45) is accel/decel with braking distance `v²/(2·dec)`, a brake floor of
  `min(1, minGait·0.5)`, and emergency decel when above walk speed and more than 1 s from the target;
- `maxTurnRadius` defaults to 2 (:374). The turn rate is `speed / turnRadius`, remapped near the end
  when autoBraking.

Root motion (`RootMotionPlayer.cs:150,272`):
- a montage pauses the agent;
- `Step` evaluates the clip's x/z/yaw `AnimationCurve`s at `elapsed += dt·playbackSpeed`;
- `Agent.Move(delta)` then pushes the result through `CorridorMove`.
`AnimationCurve.Evaluate` is native Unity (Hermite). The curve keys are asset data, which truth can
export, and the function needs a small RE or reimplementation.

Networking:
- The position goes out by the `BaseEntity` position tick, `InvokeRandomized(NetworkPositionTick,
  0.1, ±5%)` (BaseEntity.cs:1358, 3082–3101), when the prefab has `syncPosition`. Otherwise it goes
  out by `SendNetworkUpdate`.
- `NPCNetworking.Tick` (NPCNetworking.cs:40) sends a full update when lookDirection, swimDepth or
  the alert flag change, and only when the entity has subscribers.

### Engine and native calls, by method

| Call | Where | Frequency |
|---|---|---|
| `CorridorMoveWithQuery` (Burst job) / `CorridorMove` / `CorridorOptimizeAndMove` | path follow, `MoveInternal` :2096–2102 | **per frame per moving agent** |
| `CorridorFindCorners` | `RefreshCorners` :1461 (when dirty, or the steering repull at 0.35 m / 0.25 s) | ~per frame while steering |
| `CorridorIsValid` (+ replan `FindPath`) | Tick, only when `TileChangeVersion` changed or the npc-door state flipped | on tile or door change |
| `IsValidPolyRef` | `MoveInternal` when not following or on a tile change | occasional |
| `FindPath` → `CorridorSetPath` | `SetDestination` / `CalculatePath` / `CanReach` / `SetPath` | per decision (state enter, chase update) |
| `SamplePosition` (findNearestPoly + door gating) | 38 FSM call sites, `SampleReachTarget` (2 m), Warp, bind | per decision |
| `Raycast` (dtRaycast) | `HasStraightPathTo`, `State_Circle`, `Trans_HasStraightPathToTarget` | per decision or transition check |
| `FindDonutPointsInCircle` | `SampleConnectedPositions` (:1813) ← `Eqs.SampleNavigablePositions` (Eqs.cs:35) | roam, flee, dogfight picks |
| `FindDistanceToWall` | `FindClosestEdge` :1774 | rare |
| `Move` (moveAlongSurface) | `RustNavmesh.Move` | rare |
| `NavMesh.GetSettingsByID(agentTypeID).agentRadius` | `agentTypeRadius` :1039, only for `slowDownRadius` when `letUnityMoveAgentIfPossible` | once; a constant, export it |
| `GamePhysics.TraceRealm` (sphere or ray down) | `SampleGroundPositionWithPhysics` :2847 | callers' choice |
| `WaterLevel.GetWaterInfo/GetWaterDepth/GetOverallWaterDepth`, `TerrainMeta.Topology/Biome/SplatMap` | swim position, IsInWater, favored terrain, roam scoring | per decision; swim per frame |
| `Transform.position/rotation`, `TransformAccess` | sync and the batch job | per frame |
| Jobs: `IJobParallelForTransform` + Burst (`lib_burst_generated.so`) | `RunMovementTransformJob` :3056 | per frame |

`WaterAvoidance.cs` is only an enum (None/Avoid/Prefer/Refuse) used by roam scoring.
`NpcPushHelper.CoordinatePush` (68 lines) is a coordinator push. `RustNavMeshHelpers` dispatches to
the default navmesh, an independent navmesh, or the Unity navmesh.

## 2. Where the navmesh comes from

It is built at runtime and saved with the world.
- **Boot:** `SaveRestore.cs:299–301` loads `<save>.navmesh` (`RustNavigation.Load` →
  `RecastWrapper.LoadNavMesh`). If that file is missing, `BootstrapBuildNavMesh` runs
  `RebuildDefaultNavmesh` (RustNavigation.cs:182–218). It builds tiles on `RustNav.numThreads=4`
  background workers (`BackgroundTileBuilder`).
- **Tile build:**
  - Geometry has two sources. Terrain comes from the heightmap (`ExtractTerrainGeometry`,
    BackgroundTileBuilder.cs:260). Colliders come from `GamePhysics.OverlapBounds(tile, mask
    1629585665)` over mesh, box, sphere and capsule colliders (:459–598, skipping triggers, boats and
    client entities; `RustNavmeshModifierVolume` marks a collider unwalkable).
  - Native stages: `CreateHeightFieldRaw` → `CreateCompactHeightField(volumes)` → `CreatePolymesh` →
    `CreateDetailPolymesh` → `CreateNavData` → `AddPrebuiltTileToNavMesh`.
  - Tiles far from shore are culled (`cullTilesFarFromShore`).
- **Params:** there is one agent type. The values come from the prefab, and the `.navmesh` header
  holds them (`RNAV` v2): cell 1/3 m, cell height 1/3, agent height 2, radius 0.5, climb 0.75,
  slope 50°, tile 32 vx (~10.7 m), maxNodes 2048, min region 5.76. The C# defaults in
  `NavMeshBuildParams.cs:70` differ (0.25 radius, 512 vx); go by the header.
- **Runtime rebuilds** (`RebuildTilesInBounds`, async by default):
  - DecayEntity (DecayEntity.cs:469: building blocks and deployables);
  - OreResourceEntity (:152/162);
  - JunkPile (:58/99);
  - BaseVehicle (:710/749);
  - MonumentBlocker (:103).
  Each bumps `TileChangeVersion` and so invalidates corridors.
- **Doors:** `RustNavDoorGates` (992 lines) sets poly flags in door OBBs (`SetPolyFlagsInObb`,
  `allowNpcDoors`), driven by `Door.cs:508`.
- **Independent navmeshes:** `IndependantNavmesh` builds hi-res navmeshes for moving or
  self-contained areas, using `WorldToNavSpace`.
- **Saving:** `SaveNavMesh` (full) or `AppendNavMeshDelta` (dirty tiles), from SaveRestore.cs:496–505
  on every save. The managed blob is 128 B.
- `DynamicNavMesh`, `MonumentNavMesh` and `DungeonNavmesh` are legacy, `useUnityNavmesh` only
  (Trans_IsNavmeshReady.cs:62–86). The live readiness check is `Agent.IsNavMeshBuilt && isOnNavMesh`.

## 3. What truth and capture can export

- **No export is needed for the mesh itself.** Vanilla writes `.navmesh` at every save, and a
  replay window's vanilla save point already has a matching navmesh. Botfarm and the window copier
  should copy `<save>.navmesh` beside the `.sav`. Today only the `-phase` identity has one, and no
  window or `out/` copy exists.
- truth today: only `SpawnGroupDump.cs:152` records `navmesh` (the prefab has a RustNavMeshAgent).
  Nothing else navmesh-related is exported.
- Worth adding to truth (prefab data, small):
  - each Gen2 prefab's RustNavMeshAgent serialized fields: speeds, accel, decel,
    emergencyDeceleration, angularSpeed, maxTurnRadius, baseOffset, canSteer, canSwim,
    canOpenDoors, minimumGait, gaitPenalty, `letUnityMoveAgentIfPossible`, stoppingDistance,
    deviation, swim speeds, agentTypeID;
  - `NavMesh.GetSettingsByID(id).agentRadius`;
  - RootMotionPlayer clip curves (keys and tangents);
  - `syncPosition` per prefab.
- `NavMesh.CalculateTriangulation()` is useless: it reads Unity's navmesh, which is empty. The
  polygon soup is available as `GetTilePolysEx(tx, ty)` (vertices, areas, flags) for debugging or
  visualisation, but parity work should load the binary `.navmesh`.
- Size: 35 MB for 2000 m (14,210 tiles of ~10.7 m, shore-culled). A 4k map is about 4× the area,
  so expect roughly 100–150 MB per window copy (an estimate). Delta saves keep a live file growing.
  Watch disk (memory `disk-full-btrfs`); keep one copy per window, not per run.

## 4. Native: reimplement Detour or call it

- There is nothing in UnityPlayer to RE: Unity's navmesh is off. The Detour sources are
  Facepunch's fork (strings in `libRustNative.so` show paths
  `RustNative/src/Navmesh/RecastDetour/Detour{NavMesh,NavMeshQuery,PathCorridor,Crowd,...}.cpp`).
  Facepunch's additions are door-gate poly flags (`allowNpcDoors`, `includeGatedDoorPolys`),
  `FindDonutPointsInCircle` (+ `GetDonutFloodPolyVerts`), `CorridorMoveWithQuery`, flag stamps in
  `CorridorIsValid`, and the RNAV file format with LZ4.
- A Rust Detour port, or upstream recastnavigation bindings (e.g. a `recastnavigation-sys`-style
  crate; not checked), would miss those additions and the exact query filter. It would also need the
  RNAV parser. Not worth it.
- **Recommended:** a `rsf-nav` crate that `dlopen`s
  `<install>/RustDedicated_Data/Plugins/libRustNative.so` (libloading) behind a cargo feature, the
  way PhysX sits behind `physx`. Signatures are in RecastWrapper.cs:40–362. Bools return as `U1`;
  `in`/`out` Vector3 are pointers to 3 floats. `CreateMovementQuery` scratch is per thread.
  - It runs the same binary and the same glibc libm as vanilla on Linux, so results are bit-exact
    given the same inputs (memory `linux-libm-parity` only bites MSVC vs glibc).
  - We can also rebuild tiles with the same native pipeline (`CreateHeightFieldRaw...`). Its input
    must be vanilla's triangle soup: terrain from the `.map` heightmap and colliders from rsf-physics
    or `colliders4.bin`, in OverlapBounds order and with transform math matching. Tile rebuilds are
    therefore approximate until verified per tile, which `GetTilePolysEx` makes possible.
- Burst risk: the batched path (`MovementTransformJob`) runs inside `lib_burst_generated.so`.
  `Mathf.Cos`/`Sqrt` in `RotateTowardsFlat`, and `math.acos`, `math.slerp`, `quaternion.AxisAngle`,
  `LookRotationSafe`, use Burst intrinsics that may differ from Mono's double-rounded Mathf. Exact
  rotation and position need either a Ghidra read of that job (il2cpp tooling can open any .so) or a
  vector oracle that records job in/out. Positions only diverge if the step vector differs;
  `CorridorMoveWithQuery` itself is in RustNative.

## 5. Recommended boundary

**Exact (port now):**
- the FSM, transitions, senses, timings and `UnityEngine.Random` draws (the decision layer);
- gait and speed selection;
- `PathFollowingSpeed.Advance`, `RotateTowardsFlat` and deviation (Mono path; vector-check them);
- navmesh queries through libRustNative on the window's `.navmesh` (SamplePosition, FindPath,
  Raycast, FindDonutPointsInCircle, the corridor API);
- `CanReach`, `HasStraightPathTo`, `SampleReachTarget` and `lastValidPath` (C# over those queries).

**Exact once the inputs are pinned:**
- position integration. It needs the per-frame `Time.deltaTime` (and `smoothDeltaTime`) sequence
  from vanilla, the same frame grid on which the FSM ticked (the `fsm_frametime` 1 ms budget means
  not every FSM ticks every frame), and the Burst-path math above.
- Replays need a frame-dt tap and an FSM-ran-this-frame tap, the latter like the existing clock or
  census taps.

**Approximate or pinned:**
- runtime tile rebuilds: async landing frame (pin `tile_landed{tx,ty,frame}`, or force synchronous as
  the determinism spike did), and geometry input;
- root-motion curves until `AnimationCurve.Evaluate` is matched;
- swimming (`WaterLevel` waves=false is portable; check);
- `NpcPushHelper`.

**What replays should keep pinning while decisions are ported:**
1. FSM state entries and their RNG draws;
2. positions (EntityPosition) as the oracle;
3. tile-change events.
Then compare our integrated positions against the pinned ones per frame, and unpin positions
species by species once they match.

### FSM decisions that depend on locomotion results (coupling points)

- `SetDestinationWithParams` succeeding. It requires `FindPath` with status complete; a partial path
  fails `SetDestination` at :1857. This decides:
  - roam: the first candidate that succeeds wins (State_Roam.cs:120);
  - flee and flee-to-hide (State_Flee.cs:127, State_FleeToHide.cs:65);
  - circle (State_Circle.cs:55);
  - dogfight (State_DogFight.cs:89).
  Each of these states returns Failure when no candidate works.
- **RNG draw count depends on the navmesh:**
  - `SampleConnectedPositions` draws `Random.Range(0, 2π)` before calling native code;
  - the native call returns up to 8 points;
  - roam scoring then draws `Random.value` once per returned point (State_Roam.cs:66–92);
  - `SortByScoreDesc` makes no draws, but it is an unstable `List.Sort`, so ties order by
    introsort (Eqs.cs:12).
  A different point count shifts every later draw, so the navmesh must be exact before roam RNG can
  be unpinned.
- `Agent.hasPath` going false when the destination is reached, `ResetPath` runs, or a corridor move
  fails. It ends states: Roam → Success (:132); `State_MoveToTarget.cs:45`;
  `State_AnimalChase.cs:16` re-targets; Flee (:63) and DogFight (:25) hold until it goes false.
  This makes **state durations depend on integrated movement** (speed, dt, path length).
- `CanReach`: ApproachFood (:18), Howl (:17, `updateLastValidPath`), `Trans_CanReachTarget_Slow`,
  `State_MoveToLastReachablePointNearTarget` (:42, plus the `lastValidPath` geometry at :75–122).
- `HasStraightPathTo` / `Raycast`: `Trans_HasStraightPathToTarget.cs:24/27`,
  `Trans_CrocHasStraightPathToTarget`, State_Circle (:51).
- `SamplePosition`:
  - `Trans_IsTargetOnNavmesh_Slow` (2 m);
  - `Trans_IsNavmeshReady` (`IsNavMeshBuilt && isOnNavMesh`);
  - AnimalChase off-mesh snapping (:35/40);
  - GoBackToWater (:36).
- Position-derived checks after movement: home radius in roam scoring, `IsInWater`, favored
  terrain/topology, range and LOS transitions (TargetInRange, TooFarFromWater) on the moved
  position.
- `Pause`/`Unpause` (montages): unpausing `Warp`s to the transform, re-snapping with SamplePosition
  (:2579–2600).

## Next steps

1. Botfarm and windows: copy `<save>.navmesh` next to each window's `.sav`.
2. `rsf-nav`: libloading wrapper over the exports listed above, with a vector oracle (truth or
   `tools/vectors-run.sh`) that records SamplePosition/FindPath in/out from a live server to confirm
   bit-equality.
3. Taps: frame `deltaTime`/`smoothDeltaTime`, FSM-ticked-this-frame, tile-landed events.
4. Truth: per-prefab RustNavMeshAgent fields, agent radius, root-motion curves.
5. Ghidra pass on `lib_burst_generated.so` `MovementTransformJob.Execute` (or force
   `ai.batch_navmesh_pathfollowing 0` on capture servers so everything runs the Mono path; that is a
   behaviour-preserving convar, but check it is the same math).
