//! port: NPCTalking.OnConversationAction — a response's action string: the provider's result
//! action of that name (scrap cost, broadcast message).

use bevy_ecs::prelude::*;

use super::{conditions, graph, provider};
use crate::entity::inventory::PlayerInventory;

/// The player an action is being paid by, while its broadcast runs (`NPCTalking.lastActionPlayer`,
/// `GetActionPlayer`).
#[derive(Component, Debug, Clone, Copy)]
pub struct ActionPlayer(pub Entity);

/// port: NPCTalking.OnConversationAction — TODO "openvending" (`InvisibleVendingMachine`'s
/// open: `KeeperLookAt`, the Talk shop event, its loot panel); ours takes vanilla's no-machine
/// path. Every other conversing player gets the other-player-invoked node; a player short of
/// scrap the too-poor node; else the cost is used from the stacks in find order and the
/// message broadcast with the player as `lastActionPlayer`.
#[crate::probe::port(this = npc, player = player)]
pub fn on_conversation_action(world: &mut World, npc: Entity, player: Entity, action: &str) {
    let Some(ra) = provider::result_actions(world, npc).into_iter().find(|a| a.action == action) else { return };
    super::cleanup_conversing_players(world, npc);
    let Some(conv) = provider::conversation_for(world, npc) else { return };
    for other in super::conversing(world, npc) {
        if other != player {
            graph::force_speech_node(world, npc, other, &conv, graph::other_player_invoked(&conv));
        }
    }
    let stacks = scrap_stacks(world, player);
    if ra.scrap_cost - stacks.iter().map(|&(_, n)| n).sum::<i32>() > 0 {
        graph::force_speech_node(world, npc, player, &conv, graph::player_too_poor(&conv));
        return;
    }
    let mut left = ra.scrap_cost;
    for (uid, amount) in stacks {
        let n = left.min(amount);
        crate::building::pay::use_items(world, player, uid, n);
        left -= n;
        if left <= 0 {
            break;
        }
    }
    world.entity_mut(npc).insert(ActionPlayer(player));
    crate::entity::broadcast::broadcast_entity_message(world, npc, &ra.broadcast_message, ra.broadcast_range);
    world.entity_mut(npc).remove::<ActionPlayer>();
}

/// `PlayerInventory.FindItemsByItemID(scrap)`: (uid, amount) in find order.
fn scrap_stacks(world: &World, player: Entity) -> Vec<(u64, i32)> {
    let Some(id) = conditions::scrap_itemid(world) else { return Vec::new() };
    let uids = crate::guns::ammo::find_items_by_itemid(world, player, id);
    let Some(inv) = world.get::<PlayerInventory>(player) else { return Vec::new() };
    uids.into_iter().filter_map(|u| inv.containers.find(u).map(|(c, i)| (u, inv.containers.0[c].items[i].amount))).collect()
}
