//! Item containers vehicles create, load and fill. `ItemContainer` and `Item` are the engine's
//! ([`InventoryEnv`]); ports describe what to create.

use crate::entity::EntityEnv;

/// `ItemContainer.ContentsType`
pub const CONTENTS_GENERIC: i32 = 1;

/// What `Pool.Get<ItemContainer>()` plus its setup lines configure before `ServerInitialize(null, slots)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerSpec {
    pub entity_owner: u64,
    pub allowed_contents: i32,
    /// `SetOnlyAllowedItem(def)`: the item id (`None`: not called).
    pub only_allowed_item: Option<Option<i32>>,
    pub max_stack_size: i32,
    pub slots: i32,
    pub give_uid: bool,
    /// The owner's handlers bound to `onItemAddedRemoved` / `onDirty` (vanilla method names).
    pub on_item_added_removed: Option<&'static str>,
    pub on_dirty: Option<&'static str>,
}

pub trait InventoryEnv: EntityEnv {
    /// A new server container per `spec`: the engine's id for it in the calls below (not its
    /// uid: an unloaded `giveUID: false` container has none yet).
    fn create_container(&mut self, spec: &ContainerSpec) -> u64;
    /// `container.GiveUID()`
    fn give_uid(&mut self, container: u64);
    /// `container.Load(saved)` from the message's `which` container.
    fn load_container(&mut self, container: u64, which: &'static str);
    /// `container.capacity = n`
    fn set_capacity(&mut self, container: u64, n: i32);
    /// `container.GetSlot(i)`: the item uid.
    fn slot(&mut self, container: u64, i: i32) -> Option<u64>;
    /// `item.info.GetComponent<ItemModVehicleModule>().socketsTaken`
    fn sockets_taken(&mut self, item: u64) -> i32;
    /// `item.MoveToContainer(container, slot, allowStack)`
    fn move_to_container(&mut self, item: u64, container: u64, slot: i32, allow_stack: bool) -> bool;
    /// `container.canAcceptItem = owner's filter` / `container.slotIsReserved = owner's check`.
    fn set_can_accept_item(&mut self, container: u64, filter: &'static str);
    fn set_slot_is_reserved(&mut self, container: u64, check: &'static str);
    /// Bind the owner's `method` to `container.onItemAddedRemoved` (`Delegate.Combine`).
    fn add_item_added_removed(&mut self, container: u64, owner: u64, method: &'static str);
}
