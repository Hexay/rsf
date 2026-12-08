# fix-netcache handover

> Archived 2026-12-08: line finished; kept for its known farther sends and open siege-wire-s4 hit.

## Done

- `NetCache` holds the serialized `ProtoBuf.Entity` (`BaseNetworkable.ToStreamForNetwork`); `send_asked_snapshot` resends it as is (`rsf_net::CachedEntities`) to every viewer that `CanUseNetworkCache` until `InvalidateNetworkCache`.
- `net_cache::live`: a `NetworkDirty` set after the fill (SendNetworkUpdate invalidates at the call; ours queues it to the frame's end, so the fill tick is compared with the component's change tick) or a pose other than the one the cache was filled at (BaseEntity.TransformChanged; ours rewrites unchanged poses every tick, which must not count) drops it.
- `net_cache::invalidate_queued`: the frame-end send of a queued update keeps a cache filled after the call (Spawn's `SendNetworkUpdateImmediate`), as vanilla's flush then sends those bytes (`createdThisFrame` kept).
- `puppet::step`: a spawn-frame step's pose is vanilla's spawn pose, so `net_cache::repose` keeps ours' spawn cache (else the cow's spawn sends repeat and every later send shifts).
- Explicit sites: PlayerInventory.UpdateContainer (`inventory::server_update_by`), BaseProjectile.SetAmmoCount, ItemCrafter.ServerUpdate/CancelTask, WorldItem.OnItemDirty on a stack merge (`item_physics::merge`), DroppedItem.SettleOnGround/SendSettledPosition, PuzzleReset.RespawnGroups, ConVar.Server.save (`net_cache::invalidate_saved`).
- EnvSync.UpdateNetwork ported (`metabolism::env_sync`, InvokeRepeating 5 s → SendNetworkUpdate): vanilla's 5 s environment updates were missing from ours, and its cache never expired.
- Metric: `tools/entdiff.py` over an ab-bytes dir (moved Entities sends closer/farther from vanilla's, by prefab).

## Not ported

- ItemContainer.MarkDirty → entityOwner/playerOwner InvalidateNetworkCache, and StorageContainer/ContainerIOEntity.OnInventoryDirty: ours marks containers dirty as plain data at ~118 sites (`.dirty = true`) with no world. Needs an `ItemContainer::mark_dirty` that the cache can read (per-container mark count). A change-tick heuristic over the container components was tried and rejected: it fired on ours' ordering (a foodbox's LootInventory re-inserted after its first send) and moved 16k sends farther from vanilla. StorageContainer's network Save carries no contents, so only the cache's freshness is at stake.
- MapEntity.ImageUpdate, TerritoryZoneController.MarkChanged, TrainEngine.OnChildAdded: no host code in ours.
- ConVar.Server.save's InvalidateNetworkCache over saveList: no regress entry runs `server.save`, so it waits for a vector (TODO(exact) in `conn/console.rs`).
- `item::graph` `Effect::InvalidateNetworkCache`: the graph's effects are never drained live.

## Known farther sends (upstream ordering, not cache rules)

- Deployables with child entities (twitchrivals2023_desk, computerstation, 2module_camper, module seats): ours' first snapshot goes out before the children/child fields are set, so the cache holds them without; vanilla's first serialization comes after ServerInit spawned them.
- Dropped items (generic_world): `time` only, re-serialized one send early: ours' body steps write the pose after the frame's sends, vanilla's before, so the pose rule (a stand-in for NetworkPositionTick's `hasChanged`) fires a send late. Waiting for the tick instead (tried) sends their stale poses and turns corpses farther.
- net_env: EnvSync's 5 s InvokeRepeating phase against vanilla's.

## Next

- Siege hit damage at 28.863 s (siege-wire-s4): vanilla health 140.34 vs ours 140.405. Cause: the survey charge's rest pose (ours stops at contact, vanilla slides 2 cm on), from `weapons/flight.rs` `rigidbody_step`'s stand-in. fix-thrownpin pins thrown bodies to the tap's Client_BodyVelocity track; W4 (PhysX contact response for thrown bodies; rsf-physx already runs 4.1.2 for dropped items) stays open.
