# Core types breadth handover

One section per core agent (entities, player, items). Rewrite your own section, don't append.

## Entities

Branch `fix-port-entity` (worktree /srv/agents/work/rf-port-entity). Breadth pass: ports in rsf-server,
new `*_port.rs` files only, unwired (nothing calls them). Commit trailers carry `Vector-Skip` per tag.

Start here
- Queue for my types: `bash out/port-entity/queue-mine.sh` (also check.sh, test.sh) = `task port:queue -- <system>` for every
  `data/systems.toml` system, filtered to BaseEntity/BaseNetworkable/BaseCombatEntity/BaseMountable/Trigger*/
  GamePhysics/TerrainMeta/ServerMgr → `out/port-entity/mine.txt`. Census-unported (incl. ≤12-byte getters the
  queue skips): `out/port-entity/unported2.tsv`.
- Files (`out/port-entity/files.txt`): entity/{flags,hierarchy,state,transfer,trigger,entity_tree,networkable}_port.rs, combat/health_port.rs,
  vehicle/mountable_port.rs, world/terrain_meta_port.rs, physics/game_port.rs, conn/server_mgr_port.rs,
  privilege/cache_port.rs. Tests: tests/server/unit/entity_{core_ports,hierarchy_port}.rs.
- New components/resources (unwired state): `NpcFireManager`, `MovedLs`, `TransferProtection`, `TriggerBase` +
  `EntityTriggers`, `EntityTree`/`SpatialGrid`, `NetChildren`, `MaxHealthState`, `LastAttackedDir`, `Noise`,
  `Faction`, `MountableLists`, `SyncsMountedPlayers`, `PrivilegeCache`.

Existing inline code doing a method's job (exact pass: tag or merge, don't re-port)
- BaseMountable.GetMounted = `vehicle::mount::mounted_on`; BaseMountable.Save = `vehicle::mount::save`;
  BaseMountable.IsSeatClipping(6-arg) = `vehicle::clipping::clipping`.
- BaseEntity.GetLocalVelocityServer = `deployable::sam::velocity::local_velocity_server` (private).
- TerrainMeta.OutOfMargin is inline in `entity::valid_bounds::inside`.
- ServerMgr.OnEnterVisibility is inline in `entity::groups` (EnterVisibility's GroupEnter).
- BaseEntity.SetFlag/flags writes: `base::flags::set_local` (no InvalidateNetworkCache, no recursion); my
  `flags_port::set_flag_local` adds both. Merge into one writer.
- `privilege::decay::max_health` ignores `_maxHealth`/`maxHealthOverride`; `combat::health_port::max_health`
  reads them (`MaxHealthState`). Two tags of BaseCombatEntity.MaxHealth now.
- Same tags as other crates' Env ports (rsf-vehicle entity/mountable/mount_points, rsf-ai pet/hazards, rsf-io
  shared, rsf-deploy racks): SetMaxHealth, OverrideMaxHealth, TimeSinceLastNoise, GetInheritedDropVelocity,
  GetNearestBuildingPrivilege, BaseMountable.{DoServerDestroy,DisableTransferProtection,EyeCenterForPlayer},
  NpcFireManager.Add/Remove, TriggerBase.HasAnyContents. Mine are the rsf-server base versions.
- TriggerBase.OnEntityEnter/Leave/OnTriggerEnter: subclass inline in elevator/triggers, io/detector, vehicle/hurt, door_push.
- Ambiguous tag: `privilege/outside.rs` second line `BaseEntity.IsOutside` (no overload hint).

Not ported (why)
- BaseEntity.ForceUpdateTriggers/ForceUpdateTriggersAction: needs collider→trigger-entity mapping (trigger overlap
  on layer 262144 → `TriggerBase` entity); ours models triggers per system.
- BaseEntity.SetParent(BaseEntity,String,…), FindBone, Load, get_Components; BaseCombatEntity.OnAttacked(HitInfo)
  (queue: not ready), ShouldDropDeployableCorpse/TryDropCorpse (GroundWatch, Vis), ProcessAngleBasedShieldDetection
  (shields: fix-port-items/player), DebugHurt (vis.damage ddraw).
- BaseNetworkable save/stream/sync-var/occlusion families; TriggerParent jobs; GamePhysics batched (NativeArray) APIs.

Gotchas
- `bash-guard` blocks `cd X && …` and heredocs: scripts go through Write, run as `bash script`.
- Remote build adds `--message-format`: don't pass your own.
- Trailer names have no parameter list (`Vector-Skip: BaseEntity.Distance2D: …`).
- Overload hints: generic params without arity (`List`, `Func`), arrays as `BasePlayer[]`.
