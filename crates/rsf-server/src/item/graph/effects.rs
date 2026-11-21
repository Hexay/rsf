//! What a ported item method asks of the engine, in call order. The exact pass applies them.

use super::delegates::{Args, Event};
use super::{ContainerRef, ItemRef};

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// `owner`'s handler subscribed to `container`'s `event`.
    Hook { container: ContainerRef, owner: u64, event: Event, args: Args },
    /// `Item.OnDirty(item)`.
    ItemDirty(ItemRef),
    /// `BaseEntity.InvalidateNetworkCache` on an owner.
    InvalidateNetworkCache(u64),
    /// `ItemManager.RemoveItem(item, time)`.
    RemoveItem { item: ItemRef, time: f32 },
    /// `Net.sv.ReturnUID(uid)`.
    ReturnUid(u64),
    /// `BaseEntity.EnableSaving(false)` (`restore`: `RestoreCanSave`) on a held entity.
    HeldEntitySaving { entity: u64, restore: bool },
    /// `HeldEntity.SetupHeldEntity(item)`.
    SetupHeldEntity { entity: u64, item: ItemRef },
    /// `BaseEntity.Kill(mode)`; `gib` = `DestroyMode.Gib`.
    Kill { entity: u64, gib: bool },
    /// `WorldItem.RemoveItem` on a world entity.
    WorldItemRemoveItem(u64),
    /// `BaseEntity.SetFlag(flag, on)`.
    EntityFlag { entity: u64, flag: i32, on: bool },
    /// `BaseEntity.SetFlagLocal(flag, on)` (no network update of its own).
    EntityFlagLocal { entity: u64, flag: i32, on: bool },
    /// `BasePlayer.ShowToast(Error, phrase)`.
    Toast { player: u64, phrase: String },
    /// `PlayerLoot.AddContainer(container)` on the player's loot.
    LootAddContainer { player: u64, container: ContainerRef },
    /// `Invoke(action, delay)` on an entity.
    Invoke { entity: u64, action: &'static str, delay: f32 },
    /// `item.DropAndTossUpwards(container.dropPosition)`.
    DropAndTossUpwards { item: ItemRef, container: ContainerRef },
    /// `CancelInvoke(action)` on an entity.
    CancelInvoke { entity: u64, action: &'static str },
    /// `item.Drop(from.GetDropPosition() + (0, 0.5, 0), from.GetInheritedDropVelocity())` as a
    /// `DroppedItem` with `DropReason.Loot`.
    DropLoot { item: ItemRef, from: u64 },
    /// `StorageContainer.DropItems(entity)` (static, `combat::drop_items`).
    DropItems { entity: u64 },
    /// `PlayerStatistics.Add(stat, 1, Life)`.
    Stat { player: u64, stat: String },
    /// `BaseEntity.SendNetworkUpdate()`.
    SendNetworkUpdate(u64),
    /// `BaseEntity.SetParent(parent, bone)` (0: null).
    SetEntityParent { entity: u64, parent: u64, bone: u32 },
    /// `BaseEntity.limitNetworking = on`.
    LimitNetworking { entity: u64, on: bool },
    /// `DroppedItem.UpdateItemMass()`.
    UpdateItemMass(u64),
    /// `ItemModCookable.CycleCooking(item, delta)` (ported as `item::cooking`, rsf-deploy ovens).
    CycleCooking { item: ItemRef, delta: f32 },
    /// `GameManager.server.CreateEntity(prefab)`, skin/attachment, `limitNetworking`, `Spawn`.
    SpawnHeldEntity { entity: u64, prefab: u32, skin: u64 },
    /// `HeldEntity.OnItemChanged(item)`.
    HeldOnItemChanged { entity: u64, item: ItemRef },
    /// `HeldEntity.SetOwnerPlayer(player)` (0: `ClearOwnerPlayer`).
    HeldOwner { entity: u64, player: u64 },
    /// `HeldEntity.CollectedForCrafting(item, crafter)`.
    HeldCollectedForCrafting { entity: u64, item: ItemRef, crafter: u64 },
    /// `PlayerMetabolism.oxygen.Add(amount)`.
    AddOxygen { player: u64, amount: f32 },
    /// `Item.OnBroken()`. TODO(exact): port it on the graph.
    OnBroken(ItemRef),
    /// `BasePlayer.GiveItem(item)`.
    GiveItem { player: u64, item: ItemRef },
    /// `Item.Drop(…)` at the player's drop position and velocity.
    DropFromPlayer { item: ItemRef, player: u64 },
    /// `Effect.server.Run(prefab, entity, 0, zero, zero)`.
    RunEffect { prefab: String, entity: u64 },
    /// A Debug.Log* the server prints.
    Log(String),
}
