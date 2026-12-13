//! `DroppedItemContainer` over [`ItemGraph`]: its inventory, the item take-over from the
//! source containers, removal timing. The live port is `combat::drop_container`/`drop_loot`.

use crate::item::graph::container_flags::cflag;
use crate::item::graph::{ContainerRef, Effect, GContainer, ItemGraph, ItemRef};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DroppedItemContainer {
    pub entity: u64,
    pub max_item_count: i32,
    pub item_based_despawn: bool,
    pub player_steam_id: u64,
    pub player_name: Option<String>,
    pub real_capacity: i32,
    pub inventory: Option<ContainerRef>,
    pub last_looted_by: u64,
}

/// `Server.itemdespawn`, `itemdespawn_quick`, `itemdespawn_container_scale`,
/// `itemdespawn_container_max_multiplier`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Despawn {
    pub itemdespawn: f32,
    pub quick: f32,
    pub container_scale: f32,
    pub container_max_multiplier: i32,
}

impl DroppedItemContainer {
    /// port: DroppedItemContainer.get_playerName — `NameHelper.Get` returns the name as is.
    #[crate::probe::hit]
    pub fn player_name(&self) -> String {
        if self.player_steam_id == 0 && self.player_name.is_none() {
            return String::new();
        }
        self.player_name.clone().unwrap_or_default()
    }

    /// port: DroppedItemContainer.set_playerName
    #[crate::probe::hit]
    pub fn set_player_name(&mut self, v: Option<String>) {
        self.player_name = v;
    }

    /// port: DroppedItemContainer.set_LastLootedBy
    #[crate::probe::hit]
    pub fn set_last_looted_by(&mut self, v: u64) {
        self.last_looted_by = v;
    }

    /// port: DroppedItemContainer.ShouldInheritNetworkGroup
    #[crate::probe::hit]
    pub fn should_inherit_network_group(&self) -> bool {
        false
    }

    /// port: DroppedItemContainer.CreateContainer — `uid` = GiveUID's.
    #[crate::probe::hit]
    pub fn create_container(&self, g: &mut ItemGraph, uid: u64) -> ContainerRef {
        let c = g.add_container(GContainer { capacity: 2, temperature: 15.0, ..Default::default() });
        g.container_server_initialize(c, None, self.max_item_count);
        g.container_give_uid(c, uid);
        g.container_mut(c).entity_owner = self.entity;
        g.container_set_flag(c, cflag::NO_ITEM_INPUT, true);
        g.container_set_flag(c, cflag::DROPPED_ITEM_CONTAINER, true);
        c
    }

    /// port: DroppedItemContainer.TakeFrom — `1 − destroyPercent` of the sources' items; the
    /// capacity shrinks to what arrived (the old kept as `_realCapacity`).
    #[crate::probe::hit]
    pub fn take_from(&mut self, g: &mut ItemGraph, sources: &[ContainerRef], destroy_percent: f32, uid: u64, d: Despawn) {
        debug_assert!(self.inventory.is_none(), "Initializing Twice");
        let inv = self.create_container(g, uid);
        self.inventory = Some(inv);
        let destroy = crate::item::graph::mathf_clamp(destroy_percent, 0.0, 1.0);
        take_fraction_of_items(g, sources, inv, 1.0 - destroy);
        self.real_capacity = g.container(inv).capacity;
        g.container_mut(inv).capacity = g.container(inv).item_list.len() as i32;
        self.reset_removal_time(g, d);
    }

    /// port: DroppedItemContainer.DoServerDestroy — TODO(exact): needs BaseEntity.DoServerDestroy.
    #[crate::probe::hit]
    pub fn do_server_destroy(&mut self, g: &mut ItemGraph) {
        if let Some(c) = self.inventory.take() {
            g.container_enter_pool(c);
            g.containers[c.0 as usize] = None;
        }
    }

    /// port: DroppedItemContainer.ResetRemovalTime(Single) — `Invoke(RemoveMe, dur)`.
    #[crate::probe::hit]
    pub fn reset_removal_time_in(&self, g: &mut ItemGraph, dur: f32) {
        g.effects.push(Effect::Invoke { entity: self.entity, action: "DroppedItemContainer.RemoveMe", delay: dur });
    }

    /// port: DroppedItemContainer.ResetRemovalTime()
    #[crate::probe::hit]
    pub fn reset_removal_time(&self, g: &mut ItemGraph, d: Despawn) {
        let t = self.calculate_removal_time(g, d);
        self.reset_removal_time_in(g, t);
    }

    /// port: DroppedItemContainer.CalculateRemovalTime
    #[crate::probe::hit]
    pub fn calculate_removal_time(&self, g: &ItemGraph, d: Despawn) -> f32 {
        if !self.item_based_despawn {
            return d.itemdespawn * 16.0 * d.container_scale;
        }
        let mut num = d.quick;
        if let Some(c) = self.inventory {
            for &i in &g.container(c).item_list {
                let vars = crate::item::graph::item_tree::DespawnVars { quick: d.quick, base: d.itemdespawn, max_mult: d.container_max_multiplier };
                num = num.max(g.item_despawn_duration(i, vars));
            }
        }
        num
    }
}

/// port: DroppedItemContainer.TakeFractionOfItems — each source gives `movePercent` and merges
/// its stacks; the taken items go to `output`, else back to a source, else are tossed.
#[crate::probe::hit]
pub fn take_fraction_of_items(g: &mut ItemGraph, sources: &[ContainerRef], output: ContainerRef, move_percent: f32) {
    let volume = sources.iter().map(|&s| g.container(s).container_volume).max().unwrap_or(0);
    g.container_mut(output).container_volume = volume;
    let mut taken: Vec<ItemRef> = Vec::new();
    let own = g.stackable_item_ownership;
    for &s in sources {
        g.container_remove_fraction(s, &mut taken, move_percent, own);
        g.container_merge_all_stacks(s);
    }
    for i in taken {
        if g.item_move_to_container(i, output, -1, Default::default()) {
            continue;
        }
        let back = sources.iter().any(|&s| g.item_move_to_container(i, s, -1, Default::default()));
        if !back {
            // TODO(exact): needs Item.DropAndTossUpwards at the output's dropPosition.
            g.effects.push(Effect::DropAndTossUpwards { item: i, container: output });
        }
    }
}
