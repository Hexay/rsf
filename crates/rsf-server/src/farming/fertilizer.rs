//! A planter's fertilizer is its loot inventory's `fertilizer` stacks. The farm's copy
//! (`Planter::fertilizer`, slot → amount) is refreshed before each of its two readers runs —
//! a seed entering the planter (`parent::set_parent`) and a fertilizer deposit — and each one
//! `ConsumeFertilizer` takes comes back as `Effect::UseFertilizer`.

use bevy_ecs::prelude::*;

use super::{Farming, entity_of, net_id, with_farm};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

fn fertilizer_id(world: &World) -> Option<i32> {
    world.resource::<ItemDefinitions>().by_name("fertilizer").map(|d| d.itemid)
}

/// The farm's copy of planter `e`'s fertilizer stacks.
pub fn sync(world: &mut World, e: Entity) {
    let (Some(id), Some(fid)) = (net_id(world, e), fertilizer_id(world)) else { return };
    let mut stacks: Vec<(i32, i32)> = world
        .get::<LootInventory>(e)
        .map(|l| l.0.items.iter().filter(|i| i.itemid == fid).map(|i| (i.position, i.amount)).collect())
        .unwrap_or_default();
    stacks.sort();
    if let Some(mut f) = world.get_resource_mut::<Farming>()
        && let Some(p) = f.0.planters.get_mut(&id)
    {
        p.fertilizer = stacks;
    }
}

/// port: PlanterBox.OnItemAddedOrRemoved (added) — fertilizer fertilizes the growables.
#[crate::probe::hit]
pub fn on_item_added(world: &mut World, planter: Entity, itemid: i32) {
    let Some(id) = net_id(world, planter) else { return };
    if Some(itemid) != fertilizer_id(world) || !world.get_resource::<Farming>().is_some_and(|f| f.0.planters.contains_key(&id)) {
        return;
    }
    sync(world, planter);
    with_farm(world, |fm, env| rsf_farm::planter::fertilize_growables(fm, env, id));
}

/// `Item.UseItem(1)` on the fertilizer stack in `slot` of planter `planter`.
pub fn use_one(world: &mut World, planter: u64, slot: i32) {
    let (Some(e), Some(fid)) = (entity_of(world, planter), fertilizer_id(world)) else { return };
    let stack = world.get::<LootInventory>(e).and_then(|inv| inv.0.items.iter().find(|i| i.position == slot && i.itemid == fid).map(|i| i.uid));
    let Some(uid) = stack else { return };
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, 1);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let c = &mut inv.0;
    let Some(i) = c.find(uid) else { return };
    c.items[i].amount -= n;
    if c.items[i].amount <= 0 {
        c.items.remove(i);
    }
    c.dirty = true;
}
