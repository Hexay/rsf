//! Harmony routes of entity methods (docs/server/PLUGINS-HARMONY.md), as `route.rs`. Slots:
//! BaseMountable.MountPlayer (gate on the seat) `other` = the player's net id; BaseOven.SVSwitch
//! (gate on the oven) `other` = the RPC's player, `i[0]` = the bit its `msg.read` holds.

use bevy_ecs::prelude::*;
use rsf_plugins::{Route, Site, patched};

use super::route::{entity, gate};
use crate::entity::Networkable;

fn player_id(world: &World, site: Site, player: Entity) -> Option<u64> {
    world.get::<Networkable>(player).filter(|_| patched(site)).map(|n| n.id.0)
}

/// BaseMountable.MountPlayer around `body`.
pub fn mount_player(world: &mut World, seat: Entity, player: Entity, body: impl FnOnce(&mut World)) {
    let Some(other) = player_id(world, Site::BaseMountableMountPlayer, player) else { return body(world) };
    gate(world, Site::BaseMountableMountPlayer, Some(seat), Route { other, ..Route::default() }, |w, _| body(w));
}

/// BaseOven.SVSwitch around `body` (the RPC's bit is the caller's: prefixes see it in `msg.read`).
pub fn sv_switch(world: &mut World, oven: Entity, player: Entity, on: bool, body: impl FnOnce(&mut World)) {
    let Some(other) = player_id(world, Site::BaseOvenSVSwitch, player) else { return body(world) };
    gate(world, Site::BaseOvenSVSwitch, Some(oven), Route { other, i: [on.into(), 0], ..Route::default() }, |w, _| body(w));
}

/// `route::original` for these sites: a plugin's own call.
pub(super) fn original(world: &mut World, site: Site, e: Option<Entity>, call: &Route) {
    let (Some(e), Some(player)) = (e, entity(world, call.other)) else { return };
    match site {
        // Vanilla returns when the seat is taken.
        Site::BaseMountableMountPlayer if crate::vehicle::mount::mounted_on(world, e).is_none() => {
            let anchor = crate::vehicle::mount::anchor_position(world, e).into();
            crate::vehicle::mount::mount_player_unrouted(world, player, e, anchor);
        }
        Site::BaseOvenSVSwitch if world.get::<crate::base::oven::Oven>(e).is_some() => {
            crate::base::oven::sv_switch_unrouted(world, player, e, call.i[0] != 0);
        }
        _ => {}
    }
}
