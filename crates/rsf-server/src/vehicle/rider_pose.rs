//! A mounted player's pose as vanilla holds it (`BaseMountable.MountPlayer`, `MountedPlayerSync`):
//! a `Parent` seat's rider is the seat's child at its origin (identity rotation); a
//! `RepositionPerFrame` rider stays unparented with the mount anchor's world rotation. Ours keeps
//! every rider unparented (`Mounted`) and answers the saves from here.

use bevy_ecs::prelude::*;

use super::{Mounted, anchor_rotation, parent_seat};
use crate::entity::Networkable;
use crate::math::Vec3;

/// `parentEntity` of a `Parent` seat's rider: the seat's net id.
pub fn parent_uid(world: &World, player: Entity) -> Option<u64> {
    parent_seat(world, player).and_then(|s| world.get::<Networkable>(s)).map(|n| n.id.0)
}

/// `transform.localRotation.eulerAngles` of a rider: identity under a `Parent` seat, else the
/// anchor's rotation. Gotcha: vanilla's is the last `MountedPlayerSync`'s; ours reads the anchor now.
pub fn local_rotation(world: &World, player: Entity) -> Option<Vec3> {
    let seat = world.get::<Mounted>(player)?.seat;
    if parent_seat(world, player).is_some() {
        return Some(Vec3::ZERO);
    }
    Some(crate::math::unity::euler_angles(anchor_rotation(world, seat)).into())
}
