//! `StorageContainer` over [`ItemGraph`]: inventory creation, load/save hooks, loot gating.
//! Unwired breadth-pass ports; `base/` and `loot/` hold the live storage code.

use crate::item::graph::container_flags::CONTENTS_GENERIC;
use crate::item::graph::delegates::{Event, Handler};
use crate::item::graph::{ContainerRef, Effect, GContainer, ItemGraph, ItemRef};

/// `ItemCategory.All`.
pub const CATEGORY_ALL: i32 = 11;
/// `StorageContainer.RPC_OpenLoot`'s id.
pub const RPC_OPEN_LOOT: u32 = 331_989_034;
/// `BaseEntity.Flags.Open`.
pub const FLAG_OPEN: i32 = 8;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StorageContainer {
    /// This entity's net id (`entityOwner` of its inventory).
    pub entity: u64,
    pub inventory_slots: i32,
    pub drops_loot: bool,
    pub drop_loot_destroy_percent: f32,
    pub drop_floats: bool,
    pub is_lootable: bool,
    pub panel_name: String,
    pub allowed_contents: i32,
    pub allowed_item: Option<i32>,
    pub allowed_item2: Option<i32>,
    /// `allowedItems` (`None` entries: null).
    pub allowed_items: Vec<Option<i32>>,
    pub blocked_items: Option<Vec<i32>>,
    pub max_stack_size: i32,
    pub needs_building_privilege_to_use: bool,
    pub require_auth_if_not_locked: bool,
    pub must_be_mounted_to_use: bool,
    pub only_accept_category: i32,
    pub only_one_user: bool,
    pub inventory: Option<ContainerRef>,
    pub last_looted_by: u64,
    pub last_looted_by_player: u64,
    pub transferring_industrial_item: bool,
    pub trigger_inventory_dirty: bool,
    /// `cachedAdaptor`'s net id.
    pub cached_adaptor: Option<u64>,
}

/// `PlayerInventory.CanMoveFromResponse`: `(allowed, reason token)`.
pub type CanMoveFrom = (bool, &'static str);

impl StorageContainer {
    /// port: StorageContainer.get_inventory
    #[crate::probe::hit]
    pub fn inventory(&self) -> Option<ContainerRef> {
        self.inventory
    }

    /// port: StorageContainer.set_LastLootedBy
    #[crate::probe::hit]
    pub fn set_last_looted_by(&mut self, id: u64) {
        self.last_looted_by = id;
    }

    /// port: StorageContainer.set_LastLootedByPlayer
    #[crate::probe::hit]
    pub fn set_last_looted_by_player(&mut self, player: u64) {
        self.last_looted_by_player = player;
    }

    /// port: StorageContainer.get_DropsLoot
    #[crate::probe::hit]
    pub fn get_drops_loot(&self) -> bool {
        self.drops_loot
    }

    /// port: StorageContainer.CreateInventory — `uid` = `GiveUID`'s, `None`: not given.
    #[crate::probe::hit]
    pub fn create_inventory(&mut self, g: &mut ItemGraph, uid: Option<u64>) {
        debug_assert!(self.inventory.is_none(), "Double init of inventory!");
        let allowed = if self.allowed_contents == 0 { CONTENTS_GENERIC } else { self.allowed_contents };
        let c = g.add_container(GContainer {
            entity_owner: self.entity,
            allowed_contents: allowed,
            capacity: 2,
            temperature: 15.0,
            ..Default::default()
        });
        self.inventory = Some(c);
        g.container_set_only_allowed_items2(c, &self.allowed_items, &[self.allowed_item, self.allowed_item2]);
        g.container_set_blacklist(c, self.blocked_items.as_deref());
        g.container_mut(c).max_stack_size = self.max_stack_size;
        g.container_server_initialize(c, None, self.inventory_slots);
        if let Some(u) = uid {
            g.container_give_uid(c, u);
        }
        let h = Handler::External(self.entity);
        g.subscribe(c, Event::Dirty, h);
        for e in [Event::AddedRemoved, Event::AddedToStack, Event::RemovedFromStack, Event::PositionChanged, Event::CanAcceptItem] {
            g.assign(c, e, h);
        }
    }

    /// port: StorageContainer.ServerInit — the inventory part; `BaseEntity.ServerInit` follows.
    #[crate::probe::hit]
    pub fn server_init(&mut self, g: &mut ItemGraph, uid: u64) {
        match self.inventory {
            None => {
                self.create_inventory(g, Some(uid));
                // StorageContainer.OnInventoryFirstCreated is empty; subclasses override it.
            }
            Some(c) => g.container_set_blacklist(c, self.blocked_items.as_deref()),
        }
        // TODO(exact): needs BaseEntity.ServerInit
    }

    /// port: StorageContainer.PreServerLoad
    #[crate::probe::hit]
    pub fn pre_server_load(&mut self, g: &mut ItemGraph) {
        // TODO(exact): needs BaseEntity.PreServerLoad
        self.create_inventory(g, None);
    }

    /// port: StorageContainer.PostServerLoad — an inventory without uid gets one; Open cleared.
    #[crate::probe::hit]
    pub fn post_server_load(&mut self, g: &mut ItemGraph, uid: u64) {
        // TODO(exact): needs BaseEntity.PostServerLoad
        if let Some(c) = self.inventory
            && g.container(c).uid == 0
        {
            g.container_give_uid(c, uid);
        }
        g.effects.push(Effect::EntityFlag { entity: self.entity, flag: FLAG_OPEN, on: false });
        g.effects.push(Effect::SendNetworkUpdate(self.entity));
    }

    /// port: StorageContainer.DoServerDestroy — the inventory back to its pool.
    #[crate::probe::hit]
    pub fn do_server_destroy(&mut self, g: &mut ItemGraph) {
        // TODO(exact): needs BaseEntity.DoServerDestroy
        if let Some(c) = self.inventory.take() {
            g.container_enter_pool(c);
            g.containers[c.0 as usize] = None;
        }
    }

    /// port: StorageContainer.OnInventoryDirty — deferred during an industrial transfer; else
    /// the adaptor re-sorts and the network cache is invalidated.
    #[crate::probe::hit]
    pub fn on_inventory_dirty(&mut self, g: &mut ItemGraph, children: &[(u64, bool)]) {
        if self.transferring_industrial_item {
            self.trigger_inventory_dirty = true;
            return;
        }
        if let Some(_adaptor) = self.has_attached_storage_adaptor(children) {
            // TODO(exact): needs IndustrialStorageAdaptor.RequestSort
        }
        g.effects.push(Effect::InvalidateNetworkCache(self.entity));
    }

    /// port: StorageContainer.HasAttachedStorageAdaptor(IndustrialStorageAdaptor&) — cached;
    /// `children` = `(net id, is IndustrialStorageAdaptor)` in `children` order.
    #[crate::probe::hit]
    pub fn has_attached_storage_adaptor(&mut self, children: &[(u64, bool)]) -> Option<u64> {
        if self.cached_adaptor.is_some() {
            return self.cached_adaptor;
        }
        let found = children.iter().find(|c| c.1).map(|c| c.0);
        if found.is_some() {
            self.cached_adaptor = found;
        }
        found
    }

    /// port: StorageContainer.ItemFilter
    #[crate::probe::hit]
    pub fn item_filter(&self, g: &ItemGraph, _player: u64, item: ItemRef, _slot: i32) -> bool {
        self.only_accept_category == CATEGORY_ALL || g.def(item).category == self.only_accept_category
    }

    /// port: StorageContainer.GetIdealSlot
    #[crate::probe::hit]
    pub fn get_ideal_slot(&self, _player: u64, _container: ContainerRef, _item: ItemRef) -> i32 {
        -1
    }

    /// port: StorageContainer.CanMoveFrom
    #[crate::probe::hit]
    pub fn can_move_from(&self, g: &ItemGraph, _player: u64, _item: ItemRef) -> CanMoveFrom {
        let locked = self.inventory.is_some_and(|c| g.container_is_locked(c));
        (!locked, "error_containerlocked")
    }

    /// port: StorageContainer.CanOpenLootPanel — `can_be_looted` = `CanBeLooted(player)`;
    /// `lock_allows` = the lock's `OnTryToOpen` (`None`: no lock). A refused lock toasts.
    #[crate::probe::hit]
    pub fn can_open_loot_panel(&self, g: &mut ItemGraph, player: u64, can_be_looted: bool, lock_allows: Option<bool>) -> bool {
        if !can_be_looted {
            return false;
        }
        if lock_allows == Some(false) {
            g.effects.push(Effect::Toast { player, phrase: "error_containerlocked".into() });
            return false;
        }
        true
    }

    /// port: StorageContainer.AddContainers — `PlayerLoot.AddContainer(inventory)`.
    #[crate::probe::hit]
    pub fn add_containers(&self, g: &mut ItemGraph, player: u64) {
        if let Some(c) = self.inventory {
            g.effects.push(Effect::LootAddContainer { player, container: c });
        }
    }

    /// port: StorageContainer.PlayerStoppedLooting
    #[crate::probe::hit]
    pub fn player_stopped_looting(&self, g: &mut ItemGraph, _player: u64) {
        g.effects.push(Effect::EntityFlagLocal { entity: self.entity, flag: FLAG_OPEN, on: false });
        g.effects.push(Effect::SendNetworkUpdate(self.entity));
    }

    /// port: StorageContainer.OnRpcMessage — RPC_OpenLoot behind `IsVisibleTwoWay(3)`;
    /// `true`: handled here. TODO(exact): needs BaseEntity.OnRpcMessage for the rest.
    #[crate::probe::hit]
    pub fn on_rpc_message(&self, rpc: u32, has_player: bool, visible_two_way: bool, open_loot: impl FnOnce()) -> bool {
        if rpc == RPC_OPEN_LOOT && has_player {
            if visible_two_way {
                open_loot();
            }
            return true;
        }
        false
    }
}

/// port: StorageContainer.ShouldRequireAuthIfNoCodelock — `can_require` =
/// `canRequireAuthIfNoLock` (false); `has_lock` = `GetLock() != null`.
#[crate::probe::hit]
pub fn should_require_auth_if_no_codelock(can_require: bool, container_requires_auth: bool, has_lock: bool) -> bool {
    can_require && container_requires_auth && !has_lock
}
