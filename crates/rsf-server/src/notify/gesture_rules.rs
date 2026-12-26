//! Who may play a gesture (`BasePlayer.IsGestureBlocked`, `GestureConfig`) and what stops a looping one.

use bevy_ecs::prelude::*;

use super::gesture::current;
use crate::combat::{state::is_dead, wounded::is_wounded};
use crate::entity::hierarchy_port::is_npc;
use crate::entity::player::{Player, model_flags};
use crate::entity::player_flags::{get_mounted, is_admin, is_mounted, is_restrained, is_sleeping};
use crate::entity::player_stall::in_gesture;
use crate::entity::standing::is_swimming;
use crate::truth::gestures::{GestureConfig, Kind};

/// `BaseMountable.allowedGestures`: `None` off a seat, else whether `UpperBody` ones are allowed.
pub fn seat_allows(world: &World, player: Entity) -> Option<bool> {
    get_mounted(world, player).map(|s| crate::vehicle::mountable_port::allows_upper_body_gestures(world, s))
}

/// port: BasePlayer.IsGestureBlocked
/// TODO(exact): `BaseFishingRod.BlocksGestures` (a line that is out), the only held entity that blocks.
#[crate::probe::hit]
pub fn is_gesture_blocked(world: &World, player: Entity) -> bool {
    if seat_allows(world, player) == Some(false) {
        return true;
    }
    let playing = current(world, player).is_some_and(|g| g.kind != Kind::Cinematic);
    is_wounded(world, player)
        || playing
        || is_dead(world, player)
        || is_sleeping(world, player)
        || is_restrained(world, player)
}

/// port: GestureConfig.IsOwnedBy
#[crate::probe::hit]
pub fn is_owned_by(world: &World, player: Entity, g: &GestureConfig) -> bool {
    if g.force_unlock {
        return true;
    }
    match g.kind {
        Kind::Npc => is_npc(world, player),
        Kind::Cinematic => is_admin(world, player) || crate::conn::convars::flag(world, "server.cinematic", false),
        Kind::Player => is_unlocked_by(world, player, g),
    }
}

/// port: GestureConfig.IsUnlockedBy — a DLC gesture is usable by ids below 10,000,000.
/// TODO(exact): DLC licences and the Steam inventory; nobody owns anything until they exist.
#[crate::probe::hit]
fn is_unlocked_by(world: &World, player: Entity, g: &GestureConfig) -> bool {
    g.force_unlock || g.dlc_item.is_some() && crate::entity::player_flags::is_bot(world, player)
}

fn model_has(world: &World, player: Entity, flag: i32) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.model_state.flags & flag != 0)
}

fn ducked(world: &World, player: Entity) -> bool {
    model_has(world, player, model_flags::DUCKED)
}

/// port: GestureConfig.CanBeUsedBy
#[crate::probe::hit]
pub fn can_be_used_by(world: &World, player: Entity, g: &GestureConfig) -> bool {
    if is_mounted(world, player) && (g.full_body || seat_allows(world, player) == Some(false)) {
        return false;
    }
    !(g.full_body && (is_swimming(world, player) || ducked(world, player)))
}

/// `MonitorLoopingGesture`'s condition.
pub fn monitor_stops(world: &World, player: Entity) -> bool {
    let playing = current(world, player);
    let upper_body = in_gesture(world, player) && playing.is_some_and(|g| !g.full_body);
    !playing.is_some_and(|g| g.can_duck) && ducked(world, player)
        // gotcha: `modelState.sleeping`, set by an awake player's tick, so not in the frame they fall asleep
        || model_has(world, player, model_flags::SLEEPING)
        || is_wounded(world, player)
        || is_swimming(world, player)
        || is_dead(world, player)
        || seat_allows(world, player).is_some_and(|allowed| !allowed || !upper_body)
}

/// `BaseMountable.MountPlayer`: sitting down ends a gesture the seat does not allow.
pub fn on_mounted(world: &mut World, player: Entity, seat: Entity) {
    let allowed = crate::vehicle::mountable_port::allows_upper_body_gestures(world, seat);
    if in_gesture(world, player) && (!allowed || current(world, player).is_some_and(|g| g.full_body)) {
        super::gesture::cancel(world, player);
    }
}
