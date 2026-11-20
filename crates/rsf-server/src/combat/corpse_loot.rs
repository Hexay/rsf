//! Looting a corpse: `LootableCorpse.RPC_LootCorpse` opens its containers in the loot panel
//! (an NPC's only once `SetLootableIn` passed, and only its main), items come out through
//! MoveItem, and `PlayerStoppedLooting` closes it and restarts its despawn clock.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::ItemContainer as ProtoContainer;

use super::corpse::PlayerCorpse;
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::entity::player::Player;
use crate::entity::rpc::client_rpc;
use crate::entity::{NetworkDirty, Networkable};
use crate::item::Item;
use crate::item::give::SplitAnswer;
use crate::item::moves::{MoveOpts, Moving};
use crate::item::save::save_container;
use crate::loot::panel::{clear, mark_dirty, send_update};
use crate::loot::pickup::can_interact;
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::{ItemDefinitions, StringPool};

/// `StringPool.Get("RPC_LootCorpse")` (LootableCorpse.OnRpcMessage).
pub const RPC_LOOT_CORPSE: u32 = 2_278_459_738;
/// `BaseEntity.Flags.Open`.
const OPEN: i32 = 8;

/// `NPCPlayerCorpse.lootEnabled`: the sim time `EnableLooting` runs (`SetLootableIn`).
#[derive(Component, Debug, Clone, Copy)]
pub struct LootableAt(pub f32);

/// port: NPCPlayerCorpse.SetLootableIn — `Invoke(EnableLooting, when)`.
#[crate::probe::hit]
pub fn set_lootable_in(world: &mut World, corpse: Entity, when: f32) {
    let at = world.resource::<SimTime>().seconds() + when;
    world.entity_mut(corpse).insert(LootableAt(at));
}

pub fn is_corpse(world: &World, e: Entity) -> bool {
    world.get::<PlayerCorpse>(e).is_some()
}

/// port: NPCPlayerCorpse.CanLoot (no mounts here).
/// port: LootableCorpse.CanLoot
#[crate::probe::hit]
fn can_loot(world: &World, corpse: Entity) -> bool {
    let now = world.resource::<SimTime>().seconds();
    world.get::<LootableAt>(corpse).is_none_or(|l| now >= l.0)
}

/// port: NPCPlayerCorpse.CanLootContainer — an NPC's wear and belt stay out of the panel.
#[crate::probe::hit]
fn can_loot_container(world: &World, corpse: Entity, index: usize) -> bool {
    !(crate::npc::corpse::is_npc_corpse(world, corpse) && (index == 1 || index == 2))
}

fn lootable(world: &World, corpse: Entity) -> Vec<usize> {
    (0..3).filter(|&i| can_loot_container(world, corpse, i)).collect()
}

/// The containers `RPC_LootCorpse` adds, in its order.
pub fn containers(world: &World, corpse: Entity) -> Vec<ProtoContainer> {
    let Some(c) = world.get::<PlayerCorpse>(corpse) else { return Vec::new() };
    lootable(world, corpse).into_iter().map(|i| save_container(&c.containers[i])).collect()
}

/// port: LootableCorpse.RPC_LootCorpse (guard IsVisible(3)) — interactable looter, `CanLoot`,
/// `StartLootingEntity`, Open, the containers, `SendImmediate`, `RPC_ClientLootCorpse` to the
/// looter, `SendNetworkUpdate`. `false`: not a corpse.
#[crate::probe::port(this = corpse)]
pub fn rpc_loot_corpse(world: &mut World, looter: Entity, corpse: Entity) -> bool {
    if !is_corpse(world, corpse) {
        return false;
    }
    if !crate::rpc_surface::guards::test(world, looter, corpse, RPC_LOOT_CORPSE, crate::rpc_surface::Guard::IsVisible(3.0))
        || !can_interact(world, looter)
        || crate::plugins::hooks::can_loot_entity(world, looter, corpse)
        || !can_loot(world, corpse)
    {
        return true;
    }
    clear(world, looter);
    crate::loot::panel::start_looting(world, looter, corpse);
    crate::base::flags::set(world, corpse, OPEN, true);
    send_update(world, looter);
    let (Some(conn), Some(id)) = (
        world.get::<Player>(looter).and_then(|p| p.owner),
        world.get::<Networkable>(corpse).map(|n| n.id),
    ) else {
        return true;
    };
    let name = world.resource::<StringPool>().get("RPC_ClientLootCorpse");
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, Vec::new());
    world.entity_mut(corpse).insert(NetworkDirty);
    true
}

/// port: LootableCorpse.PlayerStoppedLooting — the despawn clock restarts; Open off.
#[crate::probe::hit]
pub fn stopped_looting(world: &mut World, corpse: Entity) {
    super::corpse::reset_removal_time(world, corpse);
    crate::base::flags::set(world, corpse, OPEN, false);
}

/// One of the corpse's lootable items, with its container index.
pub fn find_item(world: &World, corpse: Entity, uid: u64) -> Option<(usize, crate::item::Item)> {
    let c = world.get::<PlayerCorpse>(corpse)?;
    lootable(world, corpse)
        .into_iter()
        .find_map(|i| c.containers[i].items.iter().find(|x| x.uid == uid).map(|x| (i, x.clone())))
}

/// port: PlayerInventory.MoveItem of an item in a looted corpse: taken out of it (split to
/// `amount`) into the looter's `container` (or the ideal one). `false` when `uid` is none of its
/// lootable items.
#[crate::probe::hit]
pub fn move_from(world: &mut World, looter: Entity, corpse: Entity, uid: u64, container: u64, slot: i32, amount: i32) -> bool {
    let Some((ci, mut item)) = find_item(world, corpse, uid) else {
        return false;
    };
    if slot < -1 {
        return true;
    }
    let take = if amount <= 0 { item.amount } else { amount.clamp(1, item.amount) };
    let (had, answer) = (item.amount, crate::plugins::stack_hooks::item_split(world, corpse, &item, take));
    if take < item.amount {
        // Item.SplitItem: the part taken is a new item.
        item.uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        item.held_entity = 0;
    }
    item.amount = take;
    if let Some(part) = answer.as_ref().and_then(|a| a.part(world.resource::<ItemDefinitions>(), item.uid)) {
        item = part;
    }
    let take = item.amount;
    let moved = item.uid;
    let to = world.get::<PlayerInventory>(looter).and_then(|inv| inv.containers.container_of_uid(container));
    let rest: Option<Item> = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(looter)?;
        let res = match to {
            Some(to) => inv.containers.move_to_container(&defs, Moving::Loose(item), to, slot, MoveOpts::default()).map(|_| ()),
            None => inv.containers.give(&defs, item, None),
        };
        res.err()
    });
    let rest = rest.as_ref().map_or(0, |r| r.amount);
    let (given, left) = (take - rest, SplitAnswer::source_after(answer.as_ref(), had, take, rest));
    if given > 0
        && let Some(mut c) = world.get_mut::<PlayerCorpse>(corpse)
        && let Some(i) = c.containers[ci].items.iter().position(|x| x.uid == uid)
    {
        if left <= 0 {
            c.containers[ci].items.remove(i);
        } else {
            c.containers[ci].items[i].amount = left;
        }
        c.containers[ci].dirty = true;
        crate::entity::held_parent::on_given_to_player(world, looter, moved);
    }
    mark_dirty(world, looter);
    server_update(world, looter);
    true
}
