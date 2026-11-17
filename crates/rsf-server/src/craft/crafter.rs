//! `ItemCrafter` on the player: the craft queue, `CanCraft`, `CraftItem` (ingredients taken
//! into the task) and cancelling with refunds. The timed part is `craft::update`.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use super::take;
use crate::entity::bounds::eyes_position;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, flags};
use crate::entity::rpc::command;
use crate::entity::{NetIds, world_item};
use crate::item::Item;
use crate::item::moves::{MAIN, MoveOpts, Moving};
use crate::item::take::Want;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprint;

/// `ItemCraftTask`.
#[derive(Debug, Clone)]
pub struct CraftTask {
    /// `blueprint.targetItem.itemid`.
    pub itemid: i32,
    /// Sim seconds; 0 until the task starts.
    pub end_time: f32,
    pub task_uid: i32,
    pub cancelled: bool,
    pub amount: i32,
    pub skin_id: i32,
    /// `takenItems`: the ingredients, out of every container until used or refunded.
    pub taken: Vec<Item>,
    pub num_crafted: i32,
    pub condition_scale: f32,
    /// `workbenchEntity`: the bench whose level the task started at.
    pub workbench: Option<Entity>,
    pub attachment_id: i32,
    /// `instanceData`: given to each crafted item (a key's lock code).
    pub instance_data: Option<Box<rsf_proto::generated::protobuf::ItemInstanceData>>,
}

/// `PlayerInventory.crafting`: added to the player on its first craft.
#[derive(Component, Debug, Clone, Default)]
pub struct ItemCrafter {
    pub queue: VecDeque<CraftTask>,
    pub task_uid: i32,
}

/// `ItemDefinition.craftingStackable`.
pub fn crafting_stackable(defs: &ItemDefinitions, itemid: i32) -> i32 {
    defs.get(itemid).map_or(10, |d| d.stackable.max(10))
}

/// port: ItemCrafter.CanCraft(ItemBlueprint,int,bool) — no eras (`Era.None` allows every item),
/// no restraints. At most 8 crafting stacks queued; then every ingredient in main + belt.
#[crate::probe::hit]
pub fn can_craft(world: &World, player: Entity, bp: &Blueprint, amount: i32) -> bool {
    let defs = world.resource::<ItemDefinitions>();
    let stack = crafting_stackable(defs, bp.itemid);
    let mut load = amount as f32 / stack as f32;
    if let Some(c) = world.get::<ItemCrafter>(player) {
        for t in c.queue.iter().filter(|t| !t.cancelled) {
            load += t.amount as f32 / crafting_stackable(defs, t.itemid) as f32;
        }
    }
    if load > 8.0 || amount < 1 || amount > stack {
        return false;
    }
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return false;
    };
    bp.ingredients().into_iter().all(|(id, n)| {
        let need = n * amount;
        let conditioned = defs.get(id).is_some_and(|d| d.max_condition.is_some());
        take::usable_amount(&inv.containers, defs, id) >= need
            && (!conditioned || take::ok_condition_amount(&inv.containers, defs, id) >= need)
    })
}

/// port: ItemCrafter.CraftItem — not asleep; `CanCraft`; the next task uid; the ingredients
/// collected (unless `free`; never broken ones); queued; `note.craft_add uid itemid amount skin`.
#[crate::probe::hit]
pub fn craft_item(
    world: &mut World,
    player: Entity,
    bp: &Blueprint,
    amount: i32,
    skin_id: i32,
    attachment_id: i32,
) -> bool {
    craft_item_with(world, player, bp, amount, skin_id, attachment_id, None)
}

/// [`craft_item`] with `instanceData` (KeyLock.RPC_CreateKey).
pub fn craft_item_with(
    world: &mut World,
    player: Entity,
    bp: &Blueprint,
    amount: i32,
    skin_id: i32,
    attachment_id: i32,
    instance_data: Option<Box<rsf_proto::generated::protobuf::ItemInstanceData>>,
) -> bool {
    let asleep = world
        .get::<Player>(player)
        .is_none_or(|p| p.has(flags::SLEEPING));
    if asleep {
        return false;
    }
    let allowed = crate::plugins::player_hooks::can_craft(world, player, bp.itemid, amount, false);
    if !allowed.unwrap_or_else(|| can_craft(world, player, bp, amount)) {
        return false;
    }
    let next_uid = world.get::<ItemCrafter>(player).map_or(0, |c| c.task_uid) + 1;
    let t = crate::plugins::player_hooks::Task { itemid: bp.itemid, uid: next_uid, amount, skin: skin_id };
    // The hook comes after `taskUID++`: a cancelled task still uses its uid.
    if let Some(answer) = crate::plugins::player_hooks::item_craft(world, player, &t) {
        if let Some(mut c) = world.get_mut::<ItemCrafter>(player) { c.task_uid = next_uid; }
        return answer;
    }
    let taken = collect_ingredients(world, player, bp, amount);
    let mut crafter = world
        .get::<ItemCrafter>(player)
        .cloned()
        .unwrap_or_default();
    crafter.task_uid += 1;
    let uid = crafter.task_uid;
    crafter.queue.push_back(CraftTask {
        itemid: bp.itemid,
        end_time: 0.0,
        task_uid: uid,
        cancelled: false,
        amount,
        skin_id,
        taken,
        num_crafted: 0,
        condition_scale: 1.0,
        workbench: None,
        attachment_id,
        instance_data,
    });
    world.entity_mut(player).insert(crafter);
    let args = [uid, bp.itemid, amount, skin_id].map(|v| v.to_string());
    command(world, player, "note.craft_add", &args);
    true
}

/// port: ItemCrafter.SendToOwner — `note.craft_add` for every queued task, cancelled ones too.
#[crate::probe::hit]
pub fn send_to_owner(world: &mut World, player: Entity) {
    let connected = world
        .get::<Player>(player)
        .is_some_and(|p| p.owner.is_some());
    let Some(c) = world.get::<ItemCrafter>(player).filter(|_| connected) else {
        return;
    };
    let lines: Vec<[String; 4]> = c
        .queue
        .iter()
        .map(|t| [t.task_uid, t.itemid, t.amount, t.skin_id].map(|v| v.to_string()))
        .collect();
    for args in lines {
        command(world, player, "note.craft_add", &args);
    }
}

/// port: ItemCrafter.CollectIngredients — `CollectedForCrafting` has no subject for the
/// default blueprints' ingredients (TODO ItemModEntity/ItemModContainer ingredients).
#[crate::probe::hit]
fn collect_ingredients(
    world: &mut World,
    player: Entity,
    bp: &Blueprint,
    amount: i32,
) -> Vec<Item> {
    let mut list = Vec::new();
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world.resource_scope(|world, mut ids: Mut<NetIds>| {
            let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
                return;
            };
            for (itemid, n) in bp.ingredients() {
                let want = Want {
                    itemid,
                    amount: n * amount,
                    take_broken: false,
                    redirect: true,
                };
                let mut uid = || ids.take().0;
                take::collect_ingredient(&mut inv.containers, &defs, want, &mut list, &mut uid);
            }
        });
    });
    list
}

/// port: ItemCrafter.CancelTask — marks the task cancelled, `note.craft_done uid 0`, and moves
/// every taken item back to main (dropped, with a negative `note.inv`, if main refuses it).
#[crate::probe::hit]
pub fn cancel_task(world: &mut World, player: Entity, task_uid: i32) -> bool {
    let Some(mut crafter) = world.get::<ItemCrafter>(player).cloned() else {
        return false;
    };
    let Some(task) = crafter
        .queue
        .iter_mut()
        .find(|t| t.task_uid == task_uid && !t.cancelled)
    else {
        return false;
    };
    task.cancelled = true;
    let refund = std::mem::take(&mut task.taken);
    let hooked = crate::plugins::player_hooks::Task { itemid: task.itemid, uid: task_uid, amount: task.amount, skin: task.skin_id };
    world.entity_mut(player).insert(crafter);
    command(
        world,
        player,
        "note.craft_done",
        &[task_uid.to_string(), "0".into()],
    );
    crate::plugins::player_hooks::item_craft_cancelled(world, player, &hooked);
    for item in refund.into_iter().filter(|i| i.amount > 0) {
        refund_item(world, player, item);
    }
    true
}

fn refund_item(world: &mut World, player: Entity, item: Item) {
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        let mv = Moving::Loose(item);
        inv.containers
            .move_to_container(&defs, mv, MAIN, -1, MoveOpts::default())
            .err()
    });
    if let Some(item) = rest {
        let (itemid, amount) = (item.itemid, item.amount);
        const SITE: &str = "ItemCrafter.CancelTask";
        let down = crate::rand::value(world, SITE);
        let s = crate::rand::inside_unit_sphere(world, SITE);
        let eyes = eyes_position(world, player);
        let at = crate::math::Vec3::new(eyes.x + s[0], eyes.y - down + s[1], eyes.z + s[2]);
        let v = crate::item_physics::velocity::player_drop(world, player);
        world_item::drop_moving(world, item, at, v);
        let args = [itemid.to_string(), (-amount).to_string()];
        command(world, player, "note.inv", &args);
    }
}

/// port: ItemCrafter.CancelBlueprint — the first live task for `itemid`.
#[crate::probe::hit]
pub fn cancel_blueprint(world: &mut World, player: Entity, itemid: i32) -> bool {
    let uid = world.get::<ItemCrafter>(player).and_then(|c| {
        c.queue
            .iter()
            .find(|t| t.itemid == itemid && !t.cancelled)
            .map(|t| t.task_uid)
    });
    uid.is_some_and(|uid| cancel_task(world, player, uid))
}

/// port: ItemCrafter.CancelAll
#[crate::probe::hit]
pub fn cancel_all(world: &mut World, player: Entity) {
    let uids: Vec<i32> = world
        .get::<ItemCrafter>(player)
        .map(|c| c.queue.iter().map(|t| t.task_uid).collect())
        .unwrap_or_default();
    for uid in uids {
        cancel_task(world, player, uid);
    }
}

/// port: ItemCrafter.FastTrackTask — the task jumps the queue; the one in progress restarts.
#[crate::probe::hit]
pub fn fast_track_task(world: &mut World, player: Entity, task_uid: i32) -> bool {
    let Some(mut crafter) = world.get::<ItemCrafter>(player).cloned() else {
        return false;
    };
    let Some(i) = crafter
        .queue
        .iter()
        .position(|t| t.task_uid == task_uid && !t.cancelled)
    else {
        return false;
    };
    if i == 0 {
        return false;
    }
    crafter.queue[0].end_time = 0.0;
    if let Some(t) = crafter.queue.remove(i) {
        crafter.queue.push_front(t);
    }
    world.entity_mut(player).insert(crafter);
    command(
        world,
        player,
        "note.craft_fasttracked",
        &[task_uid.to_string()],
    );
    true
}
