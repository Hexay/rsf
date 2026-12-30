//! A `DroppedItem` stuck where it hit (`Flags.Reserved1`): kinematic, so it neither falls nor sends its position.

use bevy_ecs::prelude::*;

use super::{net_position, parented};
use crate::base::flags::RESERVED1;

/// port: DroppedItem.StickIn — after what `ServerInit` starts for any dropped item; the flag's `OnFlagsChanged` is
/// `BecomeInactive`.
#[crate::probe::hit]
pub fn stick_in(world: &mut World, e: Entity) {
    parented::server_init(world, e);
    net_position::start(world, e);
    crate::deployable::ctx::set(world, e, RESERVED1, true);
    parented::become_inactive(world, e);
}

/// port: DroppedItem.Unstick — the flag's `OnFlagsChanged` is `BecomeActive`.
#[crate::probe::hit]
pub fn unstick(world: &mut World, e: Entity) {
    if crate::base::flags::has(world, e, RESERVED1) {
        crate::deployable::ctx::set(world, e, RESERVED1, false);
        parented::become_active(world, e);
    }
}

/// `BaseEntity.Load`'s `OnFlagsChanged(0, flags)` of a saved item.
pub fn load(world: &mut World, e: Entity, flags: i32) {
    if flags & RESERVED1 != 0 {
        parented::become_inactive(world, e);
    }
}
