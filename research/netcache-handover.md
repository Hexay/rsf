# fix-netcache handover

## Done

- `NetCache` holds the serialized `ProtoBuf.Entity` (`BaseNetworkable.ToStreamForNetwork`); `send_asked_snapshot` resends it as is (`rsf_net::CachedEntities`) to every viewer that `CanUseNetworkCache` until `InvalidateNetworkCache`.
- Container-side invalidations: `entity/net_cache_items.rs`. Ours' containers are plain data dirtied at ~40 sites without the world, so a cache filled before the entity's container-holding component (PlayerInventory, LootInventory, CustomerInventory, MailboxInput, HorseInventories, DroppedItemContainer, ModularInventory, WorldItem, Magazine, ItemCrafter) last changed counts as stale. It covers ItemContainer.MarkDirty, StorageContainer/ContainerIOEntity.OnInventoryDirty, PlayerInventory.OnContentsDirty/OnItemRemoved/UpdateContainer, WorldItem.OnItemDirty, BaseProjectile.SetAmmoCount and ItemCrafter.ServerUpdate/CancelTask.
- Explicit sites: DroppedItem.SettleOnGround/SendSettledPosition (`world_item::settle_on_ground`), PuzzleReset.RespawnGroups, ConVar.Server.save (`net_cache::invalidate_saved`).

## Not ported (no host code in ours)

- MapEntity.ImageUpdate: no ImageUpdate RPC (held.rs MapEntity.Save note).
- TerritoryZoneController.MarkChanged: no TerritoryZoneController.
- TrainEngine.OnChildAdded: train storage children are not spawned.
- `item::graph` `Effect::InvalidateNetworkCache`: the graph's effects are never drained live (it's a port model); the live path is `net_cache_items`.

## Gotchas

- `NetCache.1` is the tick before the fill (`increment_change_tick`'s old value): a component mutated in the same step before the fill doesn't drop it.
- A `&mut` deref without a real change drops the cache early. That only costs a re-serialization (the pre-cache behaviour), never stale bytes.

## Next

- Siege hit damage at 28.863 s (siege-wire-s4): vanilla health 140.34 (0x430c56da) vs ours 140.405 (0x430c67ac).
