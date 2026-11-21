# Core types handover

Breadth pass: ported, tagged, unwired (no systems/RPCs/ticks). Vector-Skip trailers on every new tag.

## Items

Branch `fix-port-items`. Types: Item, ItemContainer, ItemDefinition, ItemManager, ItemMod*, DroppedItem,
DroppedItemContainer, StorageContainer, LootContainer.

**Model.** `rsf-server/src/item/graph/` is an arena `ItemGraph` mirroring vanilla's pointer graph so methods port
line by line: `ItemRef`/`ContainerRef` handles, `GItem`/`GContainer`/`GDef`/`GEntity` nodes (entity.rs is the
slice of an entity item code reads). The live server still runs the owned tree in `item::*`; the exact pass
either migrates live code onto the graph or bridges it.
- Engine side effects are queued in `ItemGraph.effects` (effects.rs), never applied.
- Container delegates: `GContainer.subs` (delegates.rs). `subscribe`/`unsubscribe`/`assign` = `+=`/`-=`/`=`;
  `fire` runs graph handlers in place and queues `Effect::Hook` for `Handler::External`. `Func<bool>` = last.
- `uids` queue = Net.sv.TakeUID: container, item and spawned-entity ids share one stream (order is output).
- `random`/`random_ints` queues stand in for Unity Random. TODO(exact): per-site streams (see rng memory).
- Item mods: `GDef.mods` (`ModEntry{object, kind}`); siblings = same `object`; dispatch in mods/mod.rs.

**Files.** graph/{container_*, item_*, def, manager, mods/*}; item/load.rs (ItemManager.Load, old model);
loot/{storage_container, storage_save, loot_container, dropped_container}.rs;
item_physics/{dropped_item, dropped_item_pose}.rs (rigidbody state; physics queries are parameters).
Tests: `tests/server/unit/item_graph.rs` (`test.sh item_graph` = `cargo test --profile sim
--no-default-features -p rsf-server --test server item_graph`).

**Already done inline elsewhere (left as is; tags may duplicate):**
- RemoveFractionOfContainer → combat/drop_container.rs (graph copy reuses its `shuffle`).
- StorageContainer.Save → persist/disk.rs; ServerInit/DoServerDestroy/OnInventoryDirty also tagged on master.
- ItemModCookable.CycleCooking → item/cooking.rs, rsf-deploy ovens (graph queues `Effect::CycleCooking`).
- FoodSpoiling RefreshRefrigeration/OnParentChanged → clocks/spoil*.rs, refrigeration.rs.
- ArmorSlot.GetRandomSlotCount → item/contents.rs `armor_slot_count`.
- Item.MoveToContainer/CanStack also exist on the old model in item/moves.rs.
- Master already tags most LootContainer/StorageContainer/DroppedItemContainer/DroppedItem lifecycle methods
  (FillLoot, SpawnLoot, RPC_OpenLoot, PlayerOpenLoot, CalculateRemovalTime, IdleDestroy, SettleOnGround …).

**Open TODO(exact)** (`git grep -c "TODO(exact)" -- crates/rsf-server/src/item/graph crates/rsf-server/src/loot
crates/rsf-server/src/item_physics/dropped_item*`): Item.Drop/DropAndTossUpwards (queued), OnBroken, base-class
calls owned by fix-port-entity (BaseEntity.ResetState/DoServerDestroy/OnParentChanging), per-slot oven temp,
IIdealSlotEntity per player/item, ItemModContainer worldWeightScale/maxWeight not in `ContainerMod`,
DroppedItem flow impulse + SleepCheck invoke (Random draws), Vector3.normalized cutoff.

**Queue.** `task port:queue -- <T.M>`; my-type list builder: scratchpad `mine.py` (census-called vs
`git grep "/// port:" origin/master`). Not done: ItemModProjectile.ServerProjectileHitEntity, Item event
accessors (add/remove_OnDirty, onCycle) — no state beyond `subs`/`on_cycle`, skip unless census-called.

**Gotchas.** Flag constants: read the decompile (ItemDefinition.Flag.Backpack = 8, BaseEntity Reserved1/2/3 =
0x80/0x100/0x200, Reserved6 = 0x4000, Disabled = 0x40, Open = 8). Vanilla null-derefs are kept as TODOs,
not reproduced as panics.
