# Core handover: Core tail

Index and conventions: research/core-handover.md.

Branch `fix-port-core3` (worktree /srv/agents/work/rf-port-core3). Types: BasePlayer, BaseEntity, BaseNetworkable,
NetworkVisibilityGrid, ServerOcclusion, ConnectionQueue, WaterLevel, ServerMgr, GlobalNetworkHandler, DecayEntity,
GamePhysics, RelationshipManager, ClanManager, PlayerCorpse, Recycler, Workbench, BuildingManager.Building,
BuildingPrivlidge, TimedExplosive. Not Analytics, EventRecord, EACServer.

Start here
- Work list: `out/core3/unported.tsv` (census keys vs this tree's ledger, type-wide prose tags ignored), from
  the scratchpad `ledger.sh`. Rebuild: `rsre ledger --repo <dir>` on a symlinked copy, never the shared out/ledger.
- Scripts: out/core3/{check.sh, test.sh <filter>, trailers.sh}. Tests: tests/server/unit/core_tail_ports.rs.
- Queue position: every row of the 19 types is done, engine/job-bound or a live path left for tagging (below).
- Env methods added: none.

Files (all unwired)
- entity/visibility/grid_port.rs (NetworkVisibilityGrid ids, room groups, layers, visible-from), entity/
  {global_handler_port, networkable_groups_port, base_misc_port}.rs; occlusion/grid/grid_port.rs.
- conn/connection_queue_port.rs (whole ConnectionQueue; side effects returned as `QueueEffect`).
- building/building_port.rs, privilege/{privilege_port, decay_entity_port}.rs, deployable/farm/workbench_port.rs.
- physics/game_overloads_port.rs, weapons/explosive/timed_port.rs, combat/player_corpse_port.rs (ragdoll state
  never exists: no server ragdolls), io/recycler_port.rs (weaver sync vars), notify/relationship_port.rs
  (reputation, eviction), clans/manager_port.rs (singleton, backend type, save field).

Tag fixes (live code, hint only): GamePhysics overloads (rsf-physics game.rs, game_port.rs `List`1`),
WaterLevel GetWaterDepth/GetWaterSurface/GetWaterOrTerrainSurface/Test/GetWaterLevel, BaseNetworkable
GetCloseConnections/HasCloseConnections/GetNetworkTime.

Cleanup for main (not done here)
- entity/map_spawn.rs:97 prose "ServerMgr's" resolves type-wide: all 57 ServerMgr methods read as ported.
- ~480 unresolved tags in the ledger (spaced or C#-keyword hints, ambiguous overloads): many "unported" rows are
  live code. entity/visibility.rs:175 AddGroups has a bad hint.
- Live, untagged: GlobalNetworkHandler (entity/global.rs is cadence only), ClanManager.BuildActionResult (overload
  hint), visibility::global_network_group = BaseNetworkable.GetGlobalNetworkGroup (wrapped).

Not ported (why)
- BasePlayer: the tick/parallel pipeline (ServerUpdateParallel, FinalizeTickParallel, SendEntityUpdates,
  CachePlayerTransforms, GetWaterFactors jobs, …) and accessors of live state (eyes, inventory, playerCollider,
  estimatedVelocity): player systems own them; tag in the exact pass.
- BaseEntity/BaseNetworkable: ClientRPC overloads, ToStream/Save/Load/Spawn chain, UpdateNetworkGroup, occlusion
  group refs: live network/persist paths. PreProcess/PostProcess/InitFaces: prefab bake (engine).
- ServerMgr LateUpdate/FixedUpdate/Initialize: main loop; DoHeartbeat/StartSteamServer/OpenConnection: Steam.
- ServerOcclusion jobs (CalculatePathsBetweenGridsJob, GenerateOcclusion*), GamePhysics NativeArray batches,
  WaterLevel GetWaterInfos/GetWaterLevels (jobs) and GetWaterInfoFromVolumes (WaterVolume triggers).
- TimedExplosive BlindAnyAI (AI brains), ExplodesUnderwater (WaterLevel.GetWaterInfo not modelled).
- RelationshipManager SERVER_ReceiveMugshot / Database: mugshot store (RelationshipManagerDB) not modelled.

TODO(exact): 23 in the new files (`git grep -c "TODO(exact)"`).
