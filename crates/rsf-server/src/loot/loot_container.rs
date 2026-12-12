//! `LootContainer` over [`ItemGraph`]: lifecycle flags, refresh countdown bookkeeping, drops.
//! Unwired breadth-pass ports; the live loot code is `loot::refresh`, `loot::fill`, `combat`.

use super::storage_container::StorageContainer;
use crate::item::graph::container_flags::cflag;
use crate::item::graph::{ContainerRef, Effect, ItemGraph, ItemRef};

/// `BaseEntity.Flags.Reserved6`.
pub const FLAG_RESERVED6: i32 = 0x4000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LootContainer {
    pub storage: StorageContainer,
    pub initial_loot_spawn: bool,
    pub block_player_item_input: bool,
    pub scrap_amount: i32,
    pub death_stat: String,
    pub has_been_looted: bool,
    pub first_looter_id: u64,
    pub time_at_loot_countdown_started: f32,
    pub current_loot_countdown_length: f32,
    pub is_loot_countdown_running: bool,
    pub is_restoring_from_save: bool,
    /// `IsInvoking(actionSpawnLoot)`.
    pub spawn_loot_invoked: bool,
}

/// What a player-initiated scrap bonus needs: `Scrap_Yield` modifier value and the carried
/// variable value.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrapYield {
    pub modifiers: bool,
    pub value: f32,
    pub variable: f32,
}

impl StorageContainer {
    /// port: StorageContainer.OnInventoryFirstCreated — an empty virtual.
    #[crate::probe::hit]
    pub fn on_inventory_first_created(&mut self, _g: &mut ItemGraph, _c: ContainerRef) {}

    /// port: StorageContainer.OnItemAddedOrRemoved — an empty virtual (LootContainer overrides).
    #[crate::probe::hit]
    pub fn on_item_added_or_removed(&mut self, _item: ItemRef, _added: bool, _source: u64) {}

    /// port: StorageContainer.OnItemAddedToStack — an empty virtual.
    #[crate::probe::hit]
    pub fn on_item_added_to_stack(&mut self, _item: ItemRef, _amount: i32, _source: u64) {}

    /// port: StorageContainer.DropBonusItems — an empty virtual (LootContainer overrides).
    #[crate::probe::hit]
    pub fn drop_bonus_items(&self, _g: &mut ItemGraph, _initiator: u64, _c: Option<ContainerRef>) {}
}

impl LootContainer {
    /// port: LootContainer.ShouldDropItemsIndividually
    #[crate::probe::hit]
    pub fn should_drop_items_individually(&self) -> bool {
        true
    }

    /// port: LootContainer.OnAttacked — base only. TODO(exact): needs BaseCombatEntity.OnAttacked.
    #[crate::probe::hit]
    pub fn on_attacked(&mut self) {}

    /// port: LootContainer.InitShared — base only. TODO(exact): needs BaseNetworkable.InitShared.
    #[crate::probe::hit]
    pub fn init_shared(&mut self) {}

    /// port: LootContainer.get_actionSpawnLoot — the cached `SpawnLoot` delegate; an invoke key.
    #[crate::probe::hit]
    pub fn action_spawn_loot(&self) -> &'static str {
        "LootContainer.SpawnLoot"
    }

    /// port: LootContainer.ResetState — TODO(exact): needs BaseEntity.ResetState after.
    #[crate::probe::hit]
    pub fn reset_state(&mut self) {
        self.first_looter_id = 0;
        self.time_at_loot_countdown_started = 0.0;
        self.current_loot_countdown_length = 0.0;
        self.is_loot_countdown_running = false;
        self.is_restoring_from_save = false;
    }

    /// port: LootContainer.PreServerLoad
    #[crate::probe::hit]
    pub fn pre_server_load(&mut self, g: &mut ItemGraph) {
        self.storage.pre_server_load(g);
        self.is_restoring_from_save = true;
    }

    /// port: LootContainer.ServerInit — `spawn_loot` = SpawnLoot (loot::refresh), `birthday` =
    /// `PlayerInventory.IsBirthday()`. TODO(exact): the deep-sea NavMeshObstacle carving.
    #[crate::probe::hit]
    pub fn server_init(&mut self, g: &mut ItemGraph, uid: u64, birthday: bool, spawn_loot: impl FnOnce(&mut Self, &mut ItemGraph)) {
        self.storage.server_init(g, uid);
        if self.initial_loot_spawn && !self.is_restoring_from_save {
            spawn_loot(self, g);
        }
        if self.block_player_item_input
            && !g.loading_save
            && let Some(c) = self.storage.inventory
        {
            g.container_set_flag(c, cflag::NO_ITEM_INPUT, true);
        }
        let e = self.storage.entity;
        g.effects.push(Effect::EntityFlag { entity: e, flag: FLAG_RESERVED6, on: birthday });
        g.effects.push(Effect::SendNetworkUpdate(e));
    }

    /// port: LootContainer.OnItemAddedOrRemoved
    #[crate::probe::hit]
    pub fn on_item_added_or_removed(&mut self, _item: ItemRef, added: bool, _source: u64) {
        if !added {
            self.has_been_looted = true;
        }
    }

    /// port: LootContainer.PostServerLoad
    #[crate::probe::hit]
    pub fn post_server_load(&mut self, g: &mut ItemGraph, uid: u64) {
        self.storage.post_server_load(g, uid);
        if self.block_player_item_input
            && let Some(c) = self.storage.inventory
        {
            g.container_set_flag(c, cflag::NO_ITEM_INPUT, true);
        }
    }

    /// port: LootContainer.DoServerDestroy
    #[crate::probe::hit]
    pub fn do_server_destroy(&mut self, g: &mut ItemGraph) {
        self.cancel_loot_refresh_countdown(g);
        self.storage.do_server_destroy(g);
    }

    /// port: LootContainer.CancelLootRefreshCountdown
    #[crate::probe::hit]
    pub fn cancel_loot_refresh_countdown(&mut self, g: &mut ItemGraph) {
        if self.spawn_loot_invoked {
            self.spawn_loot_invoked = false;
            g.effects.push(Effect::CancelInvoke { entity: self.storage.entity, action: self.action_spawn_loot() });
        }
        self.is_loot_countdown_running = false;
    }

    /// port: LootContainer.DropBonusItems — a player's Scrap_Yield bonus above the base scrap,
    /// whole units dropped as `DropReason.Loot`, the fraction carried in the modifier.
    /// `scrap` = `ItemManager.Items.Scrap`'s itemid.
    #[crate::probe::hit]
    pub fn drop_bonus_items(&self, g: &mut ItemGraph, initiator_player: Option<&mut ScrapYield>, container: Option<ContainerRef>, scrap: Option<i32>) {
        let (Some(p), Some(_)) = (initiator_player, container) else { return };
        let Some(scrap) = scrap.filter(|_| self.scrap_amount > 0) else { return };
        let num = if p.modifiers { 1.0 + p.value } else { 0.0 };
        if num <= 1.0 || num.is_nan() {
            return;
        }
        let mut variable = p.variable;
        let num2 = (self.scrap_amount as f32 * num - self.scrap_amount as f32).max(0.0);
        variable += num2;
        let mut num3 = 0;
        if variable >= 1.0 {
            num3 = crate::math::cast::f32_i32(variable);
            variable -= num3 as f32;
        }
        p.variable = variable;
        if num3 > 0 && let Some(i) = g.item_manager_create(scrap, num3, 0, false) {
            g.effects.push(Effect::DropLoot { item: i, from: self.storage.entity });
        }
    }

    /// port: LootContainer.DropItems — a player's kill hands them ownership first.
    /// `set_owner` = `Item.SetItemOwnership(player, LootedPhrase)`.
    #[crate::probe::hit]
    pub fn drop_items(&self, g: &mut ItemGraph, initiator_is_player: bool, mut set_owner: impl FnMut(&mut ItemGraph, ItemRef)) {
        if initiator_is_player && let Some(c) = self.storage.inventory {
            for i in g.container(c).item_list.clone() {
                set_owner(g, i);
            }
        }
        // TODO(exact): needs StorageContainer.DropItems (ported as combat::drop_items) on the graph.
        g.effects.push(Effect::DropItems { entity: self.storage.entity });
    }

    /// port: LootContainer.OnDied — the death stat to the initiating player after the base.
    /// TODO(exact): needs BaseCombatEntity.OnDied; Analytics are not modelled.
    #[crate::probe::hit]
    pub fn on_died(&self, g: &mut ItemGraph, initiator_player: Option<u64>) {
        g.effects.push(Effect::DropItems { entity: self.storage.entity });
        if let Some(p) = initiator_player
            && !self.death_stat.is_empty()
        {
            g.effects.push(Effect::Stat { player: p, stat: self.death_stat.clone() });
        }
    }
}
