# fix-netcache handover

## Done

- `NetCache` holds the serialized `ProtoBuf.Entity` (`BaseNetworkable.ToStreamForNetwork`); `send_asked_snapshot` resends it as is (`rsf_net::CachedEntities`) to every viewer that `CanUseNetworkCache` until `InvalidateNetworkCache`.
- `net_cache::live`: a pending `NetworkDirty` (SendNetworkUpdate invalidates at the call; ours queues it to the frame's end) or a pose other than the one the cache was filled at (BaseEntity.TransformChanged; ours rewrites unchanged poses every tick, which must not count) drops it.
- Explicit sites: PlayerInventory.UpdateContainer (`inventory::server_update_by`), BaseProjectile.SetAmmoCount, ItemCrafter.ServerUpdate/CancelTask, WorldItem.OnItemDirty on a stack merge (`item_physics::merge`), DroppedItem.SettleOnGround/SendSettledPosition, PuzzleReset.RespawnGroups, ConVar.Server.save (`net_cache::invalidate_saved`).
- EnvSync.UpdateNetwork ported (`metabolism::env_sync`, InvokeRepeating 5 s → SendNetworkUpdate): vanilla's 5 s environment updates were missing from ours, and its cache never expired.
- Metric: `tools/entdiff.py` over an ab-bytes dir (moved Entities sends closer/farther from vanilla's, by prefab).

## Not ported

- ItemContainer.MarkDirty → entityOwner/playerOwner InvalidateNetworkCache, and StorageContainer/ContainerIOEntity.OnInventoryDirty: ours marks containers dirty as plain data at ~118 sites (`.dirty = true`) with no world. Needs an `ItemContainer::mark_dirty` that the cache can read (per-container mark count). A change-tick heuristic over the container components was tried and rejected: it fired on ours' ordering (a foodbox's LootInventory re-inserted after its first send) and moved 16k sends farther from vanilla. StorageContainer's network Save carries no contents, so only the cache's freshness is at stake.
- MapEntity.ImageUpdate, TerritoryZoneController.MarkChanged, TrainEngine.OnChildAdded: no host code in ours.
- `item::graph` `Effect::InvalidateNetworkCache`: the graph's effects are never drained live.

## Known farther sends (upstream ordering, not cache rules)

- Deployables with child entities (twitchrivals2023_desk, computerstation, 2module_camper, module seats): ours' first snapshot goes out before the children/child fields are set, so the cache holds them without; vanilla's first serialization comes after ServerInit spawned them.
- Dropped items (generic_world): `time` only, a frame later than vanilla's.

## Next

- Siege hit damage at 28.863 s (siege-wire-s4): vanilla health 140.34 (0x430c56da) vs ours 140.405 (0x430c67ac).
