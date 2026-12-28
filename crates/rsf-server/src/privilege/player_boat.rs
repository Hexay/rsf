//! Who may use a finished `PlayerBoat`'s parts (PlayerBoat.cs:470-507). Nothing here builds, locks or authorizes a
//! boat: its wheel's code and its privilege's list are the restored records'.

use bevy_ecs::prelude::*;

use super::cache_port::simple_privilege_is_authed;
use crate::children::parented_children;
use crate::deployable::ctx;
use crate::entity::saved::Restored;
use crate::events::cargo::sub_entities_port::get_parent_player_boat;

/// port: PlayerBoat.IsPlayerAuthedOnChildEntity — of a live player.
#[crate::probe::hit]
pub fn is_player_authed_on_child_entity(world: &mut World, entity: Entity, player: Entity, authed_if_no_priv_or_lock: bool) -> bool {
    get_parent_player_boat(world, Some(entity), false).is_some_and(|boat| is_player_authed(world, boat, player, authed_if_no_priv_or_lock))
}

/// port: PlayerBoat.IsPlayerAuthed
#[crate::probe::hit]
fn is_player_authed(world: &mut World, boat: Entity, player: Entity, authed_if_no_priv_or_lock: bool) -> bool {
    let Some(wheel) = child_of_type(world, boat, "SteeringWheel") else { return authed_if_no_priv_or_lock };
    let wheel_record = world.get::<Restored>(wheel).and_then(|r| r.0.steering_wheel.as_ref());
    let locked = wheel_record.and_then(|w| w.lock_code.as_deref()).is_some_and(|code| !code.is_empty());
    match child_of_type(world, wheel, "PlayerBoatPrivilege") {
        Some(privilege) if locked => simple_privilege_is_authed(world, privilege, player),
        _ => authed_if_no_priv_or_lock,
    }
}

fn child_of_type(world: &mut World, e: Entity, class: &str) -> Option<Entity> {
    parented_children(world, e).into_iter().find(|&c| ctx::is(world, c, class))
}
