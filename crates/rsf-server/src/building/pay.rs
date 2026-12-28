//! Paying for a placement or an upgrade: `Planner.CanAffordToPlace` / `PayForPlacement`,
//! `BuildingBlock.CanAffordUpgrade` / `PayForUpgrade`, over `crate::item::take`.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::ItemAmountList;

use super::defs::Cost;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIds, NetIndex, kill};
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::nested;
use crate::item::take::{player_amount, player_take, splitter, use_item as use_up};
use crate::truth::ItemDefinitions;

/// `Client_OnRepairFailedResources`.
const REPAIR_FAILED_RESOURCES: &str = "Client_OnRepairFailedResources";

/// How the cost toast is built: `Command(cmd, args…)` quotes each argument (`PayForPlacement`),
/// `PayForUpgrade` concatenates one string (`"note.inv " + itemid + " " + -amount`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toast {
    Quoted,
    Concatenated,
}

/// port: PlayerInventory.GetAmount(Int32,Boolean,Boolean) — the defaults (no backpack, no redirects).
#[crate::probe::port(ent = None, user = None)]
pub fn get_amount(world: &World, player: Entity, itemid: i32) -> i32 {
    world.get::<PlayerInventory>(player).map_or(0, |inv| {
        player_amount(&inv.containers, world.resource::<ItemDefinitions>(), itemid, false, false)
    })
}

/// Every cost covered (`(float)GetAmount(itemid) < amount` fails).
pub fn has_amounts(world: &World, player: Entity, cost: &[Cost]) -> bool {
    cost.iter()
        .all(|c| get_amount(world, player, c.itemid) as f32 >= c.amount)
}

/// port: Item.Remove (`ItemModEntity.OnRemove`: the held entity is killed; then the associated
/// entity's).
#[crate::probe::hit]
pub fn remove_item(world: &mut World, item: &Item) {
    if let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).filter(|_| item.held_entity != 0) {
        kill::kill(world, e);
    }
    crate::entity::associated::on_remove(world, item);
}

/// port: PlayerInventory.Take(List,Int32,Int32)
#[crate::probe::hit]
pub fn take(world: &mut World, player: Entity, itemid: i32, amount: i32) -> Vec<Item> {
    let answer = crate::plugins::stack_hooks::take_split(
        world,
        player,
        |w| w.get::<PlayerInventory>(player).map(|i| i.containers.clone()),
        |c, defs, split| {
            player_take(c, defs, itemid, amount, &mut Vec::new(), split);
        },
    );
    let mut collect = Vec::new();
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world.resource_scope(|world, mut ids: Mut<NetIds>| {
            if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
                let mut split = splitter(|| ids.take().0, answer.as_ref());
                player_take(&mut inv.containers, &defs, itemid, amount, &mut collect, &mut split);
            }
        });
    });
    if amount != 0 {
        crate::item::removes::do_removes(world);
    }
    collect
}

/// port: PlayerInventory.UseAmount — `ItemContainer.UseAmount` on main, belt and wear, each from its last item.
#[crate::probe::hit]
pub fn use_amount(world: &mut World, player: Entity, itemid: i32, mut amount: i32) {
    for c in [MAIN, BELT, WEAR] {
        let found: Vec<(u64, i32)> = world
            .get::<PlayerInventory>(player)
            .map(|i| i.containers.0[c].items.iter().rev().filter(|i| i.itemid == itemid && i.amount > 0).map(|i| (i.uid, i.amount)).collect())
            .unwrap_or_default();
        for (uid, held) in found {
            if amount <= 0 {
                return;
            }
            let n = held.min(amount);
            use_items(world, player, uid, n);
            amount -= n;
        }
    }
}

/// `UseItem(1)`: see `use_items`.
pub fn use_item(world: &mut World, player: Entity, uid: u64) {
    use_items(world, player, uid, 1);
}

/// port: Item.UseItem(int) on the player's item `uid`, nested ones included (`Remove` when used up).
#[crate::probe::hit]
pub fn use_items(world: &mut World, player: Entity, uid: u64, n: i32) {
    let n = crate::plugins::item_hooks::item_use(world, player, uid, n);
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some(top) = inv.containers.0.iter_mut().find(|c| nested::holds(c, uid)) else {
        return;
    };
    let Some((holder, i)) = nested::holder_mut(top, uid).and_then(|h| h.find(uid).map(|i| (h, i))) else {
        return;
    };
    let owned = n > 0 && crate::item::take::ownership_marks_dirty(&holder.items[i], n);
    let used_up = use_up(&mut holder.items[i], n);
    let dirty = if used_up { owned } else { n > 0 };
    holder.dirty |= dirty;
    top.dirty |= dirty;
    if !used_up {
        return;
    }
    crate::item::removes::remove_player_item(world, player, uid);
}

/// port: Planner.CanAffordToPlace — deployables always (the item is the cost).
#[crate::probe::hit]
pub fn can_afford(world: &World, player: Entity, cost: &[Cost], deployable: bool) -> bool {
    deployable
        || (world.get::<PlayerInventory>(player).is_some() && has_amounts(world, player, cost))
}

/// port: Planner.PayForPlacement — the deployable's item used once, or `pay_costs`.
#[crate::probe::hit]
pub fn pay(world: &mut World, player: Entity, cost: &[Cost], deployable: Option<u64>) {
    match deployable {
        Some(uid) => use_item(world, player, uid),
        None => pay_costs(world, player, cost, Toast::Quoted),
    }
}

/// Each cost taken (`Take(list, itemid, (int)amount)`) with its `note.inv itemid -amount`
/// toast, then every taken item removed (`PayForPlacement` / `PayForUpgrade`).
pub fn pay_costs(world: &mut World, player: Entity, cost: &[Cost], toast: Toast) {
    let mut taken = Vec::new();
    for c in cost {
        taken.extend(take(world, player, c.itemid, crate::math::cast::f32_i32(c.amount)));
        let (id, n) = (c.itemid.to_string(), (-c.amount).to_string());
        match toast {
            Toast::Quoted => crate::entity::rpc::command(world, player, "note.inv", &[id, n]),
            Toast::Concatenated => {
                crate::entity::rpc::raw_command(world, player, &format!("note.inv {id} {n}"))
            }
        }
    }
    for item in &taken {
        remove_item(world, item);
    }
}

/// `ClientRPC(Player, "Client_OnRepairFailedResources", ItemAmountList)` — the cost the player lacked.
pub fn send_failed_resources(world: &mut World, player: Entity, cost: &[Cost]) {
    let (Some(conn), Some(id)) = (
        world
            .get::<crate::entity::player::Player>(player)
            .and_then(|p| p.owner),
        world
            .get::<crate::entity::Networkable>(player)
            .map(|n| n.id),
    ) else {
        return;
    };
    let msg = ItemAmountList {
        item_id: cost.iter().map(|c| c.itemid).collect(),
        amount: cost.iter().map(|c| crate::math::cast::f32_i32(c.amount) as f32).collect(),
    };
    let name = world
        .resource::<crate::truth::StringPool>()
        .get(REPAIR_FAILED_RESOURCES);
    crate::entity::rpc::client_rpc(
        &mut world.resource_mut::<crate::net::Outbox>(),
        conn,
        id,
        name,
        msg.to_bytes().unwrap_or_default(),
    );
}
