//! Paying for a placement: `Planner.CanAffordToPlace` / `PayForPlacement` over
//! `PlayerInventory.GetAmount` / `Take` (main, belt, wear) and `Item.UseItem` for deployables.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::ItemAmountList;

use super::defs::Cost;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIds, NetIndex, kill};
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::truth::ItemDefinitions;

/// `Client_OnRepairFailedResources`.
const REPAIR_FAILED_RESOURCES: &str = "Client_OnRepairFailedResources";

/// port: PlayerInventory.GetAmount(int) — main + belt + wear.
pub fn get_amount(inv: &PlayerInventory, itemid: i32) -> i32 {
    inv.containers
        .0
        .iter()
        .flat_map(|c| c.items.iter())
        .filter(|i| i.itemid == itemid)
        .map(|i| i.amount)
        .sum()
}

/// port: Item.Remove (`ItemModEntity.OnRemove`: the held entity is killed).
fn remove_item(world: &mut World, item: &Item) {
    if item.held_entity == 0 {
        return;
    }
    if let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)) {
        kill::kill(world, e);
    }
}

/// port: PlayerInventory.Take(collect, itemid, amount) → ItemContainer.Take per container:
/// stacks in order, the last one split (`SplitItem`: a new uid), whole ones taken out.
pub fn take(world: &mut World, player: Entity, itemid: i32, amount: i32) -> Vec<Item> {
    let mut collect = Vec::new();
    let mut left = amount;
    for c in [MAIN, BELT, WEAR] {
        if left <= 0 {
            break;
        }
        let stacks: Vec<(u64, i32)> = world
            .get::<PlayerInventory>(player)
            .map(|inv| {
                inv.containers.0[c]
                    .items
                    .iter()
                    .filter(|i| i.itemid == itemid)
                    .map(|i| (i.uid, i.amount))
                    .collect()
            })
            .unwrap_or_default();
        for (uid, have) in stacks {
            if left <= 0 {
                break;
            }
            if have > left {
                let new_uid = world.resource_mut::<NetIds>().take().0;
                let split = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
                    world
                        .get_mut::<PlayerInventory>(player)?
                        .containers
                        .split(&defs, uid, left, new_uid)
                });
                collect.extend(split);
                left = 0;
                break;
            }
            left -= have;
            if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
                && let Some(item) = inv.containers.0[c].remove(uid)
            {
                collect.push(item);
            }
        }
    }
    collect
}

/// port: Item.UseItem(1) on the item `uid`: a stack shrinks, its last one is removed.
pub fn use_item(world: &mut World, player: Entity, uid: u64) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let Some((c, i)) = inv.containers.find(uid) else {
        return;
    };
    let cont = &mut inv.containers.0[c];
    cont.items[i].amount -= 1;
    if let Some(shares) = cont.items[i].ownership.as_mut()
        && let Some(last) = shares.last_mut()
    {
        last.amount -= 1;
        if last.amount <= 0 {
            shares.pop();
        }
    }
    cont.dirty = true;
    if cont.items[i].amount > 0 {
        return;
    }
    let Some(item) = cont.remove(uid) else {
        return;
    };
    if inv.active_item == uid {
        inv.active_item = 0;
    }
    remove_item(world, &item);
}

/// port: Planner.CanAffordToPlace — deployables always (the item is the cost).
pub fn can_afford(world: &World, player: Entity, cost: &[Cost], deployable: bool) -> bool {
    if deployable {
        return true;
    }
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return false;
    };
    cost.iter()
        .all(|c| get_amount(inv, c.itemid) as f32 >= c.amount)
}

/// port: Planner.PayForPlacement — the deployable's item used once, or each cost taken with
/// its `note.inv itemid -amount` toast, the taken items removed.
pub fn pay(world: &mut World, player: Entity, cost: &[Cost], deployable: Option<u64>) {
    if let Some(uid) = deployable {
        use_item(world, player, uid);
        return;
    }
    let mut taken = Vec::new();
    for c in cost {
        taken.extend(take(world, player, c.itemid, c.amount as i32));
        crate::entity::rpc::command(
            world,
            player,
            "note.inv",
            &[c.itemid.to_string(), (-c.amount).to_string()],
        );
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
        amount: cost.iter().map(|c| c.amount as i32 as f32).collect(),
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
