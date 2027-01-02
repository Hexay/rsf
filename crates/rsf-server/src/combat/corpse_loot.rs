//! Looting a corpse: `LootableCorpse.RPC_LootCorpse` opens its containers in the loot panel
//! (an NPC's only once `SetLootableIn` passed, and only its main), items come out through
//! MoveItem, and `PlayerStoppedLooting` closes it and restarts its despawn clock.

use bevy_ecs::prelude::*;

use super::corpse::PlayerCorpse;
use crate::entity::player::Player;
use crate::entity::rpc::client_rpc;
use crate::entity::{NetworkDirty, Networkable};
use crate::loot::component_take::{settle_in, take_out};
use crate::loot::panel::{clear, send_update};
use crate::loot::player_loot::{LootRef, add_container};
use crate::loot::pickup::can_interact;
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::{Prefabs, StringPool};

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
    let n = world.get::<PlayerCorpse>(corpse).map_or(0, |c| c.containers.len());
    (0..n).filter(|&i| can_loot_container(world, corpse, i)).collect()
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
    let prefabs = world.resource::<Prefabs>();
    let players = world.get::<Networkable>(corpse).and_then(|n| prefabs.get(n.prefab_id)).is_some_and(|p| p.is("PlayerCorpse"));
    let owner = world.get::<PlayerCorpse>(corpse).map_or(0, |c| c.player_steam_id);
    if players && !super::safe_zone_loot::corpse_on_start_being_looted(world, looter, corpse, owner) {
        return true;
    }
    crate::loot::panel::start_looting(world, looter, corpse);
    crate::base::flags::set(world, corpse, OPEN, true);
    for i in lootable(world, corpse) {
        add_container(world, looter, LootRef::Corpse(corpse, i));
    }
    send_update(world, looter);
    crate::entity::loot_rads::radioactive_loot_check(world, looter);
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
    let Some((ci, item)) = find_item(world, corpse, uid) else {
        return false;
    };
    take_out(world, looter, corpse, item, container, slot, amount, |world, left| {
        if let Some(mut c) = world.get_mut::<PlayerCorpse>(corpse) {
            settle_in(&mut c.containers[ci], uid, left);
        }
    })
}
