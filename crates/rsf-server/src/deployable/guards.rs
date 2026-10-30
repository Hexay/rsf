//! The `RPC_Server` conditionals of a declaration, in the generated `OnRpcMessage`'s order
//! (CallsPerSecond first; `surface::by_id` sorts them).

use bevy_ecs::prelude::*;

use super::ctx::Rpc;
use super::surface::Guard;
use crate::entity::guards::{is_visible, is_visible_two_way, max_distance};

/// The first guard the call fails, if any.
pub fn first_failed(world: &mut World, rpc: &Rpc, id: u32, guards: &[Guard]) -> Option<Guard> {
    guards.iter().copied().find(|&g| !passes(world, rpc, id, g))
}

fn passes(world: &mut World, rpc: &Rpc, id: u32, g: Guard) -> bool {
    let (p, t) = (rpc.player, rpc.target);
    match g {
        Guard::CallsPerSecond(n) => crate::entity::rpc_server::calls_per_second(world, p, id, n),
        Guard::IsVisible(d) => is_visible(world, t, p, d),
        Guard::IsVisibleTwoWay(d) => is_visible_two_way(world, t, p, d),
        Guard::MaxDistance { max, check_parent } => {
            max_distance(world, t, p, max)
                || check_parent
                    && crate::children::parent_of(world, t).is_some_and(|pe| max_distance(world, pe, p, max))
        }
        Guard::FromOwner => from_owner(world, p, t),
        Guard::IsActiveItem => crate::melee::is_active_item(world, p, t),
        Guard::FromMounted => from_mounted(world, p, t),
        Guard::FromOwnerOrMounted => from_owner(world, p, t) || from_mounted(world, p, t),
    }
}

/// port: BaseEntity.RPC_Server.FromOwner.Test — the player itself, its child, or its child's child.
pub fn from_owner(world: &World, player: Entity, ent: Entity) -> bool {
    if ent == player {
        return true;
    }
    let parent = |e: Entity| {
        crate::entity::held::owner_player(world, e).or_else(|| crate::children::parent_of(world, e))
    };
    match parent(ent) {
        Some(p) if p == player => true,
        Some(p) => parent(p) == Some(player),
        None => false,
    }
}

/// port: BaseEntity.RPC_Server.FromMounted.Test — the entity, or its parent, is a mountable the
/// player sits on.
fn from_mounted(world: &World, player: Entity, ent: Entity) -> bool {
    let on = |e: Entity| crate::vehicle::mount::mounted_on(world, e) == Some(player);
    on(ent) || crate::children::parent_of(world, ent).is_some_and(on)
}
