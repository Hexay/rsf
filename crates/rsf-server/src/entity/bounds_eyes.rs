//! A mounted player's eye (`PlayerEyes` through `BaseMountable.EyePositionForPlayer`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::Networkable;
use super::world_frame;
use crate::truth::Prefabs;

/// `eyes.worldMountedPosition`: the seat's `EyePositionForPlayer` (zero falls through).
/// Gotcha: a bone-parented seat (crane operator, horse, bike) falls through too: ours doesn't
/// pose the bone, so its frame is off by metres (alloweditems-crateuid-s7: fuel loot > 3 m).
pub(super) fn world_mounted_position(world: &World, player: Entity) -> Option<PVec3> {
    let seat = world.get::<crate::vehicle::mount::Mounted>(player)?.seat;
    if world.get::<crate::weapons::world_object::Parented>(seat).is_some_and(|p| p.bone != 0) {
        return None;
    }
    let eye = eye_position_for_player(world, seat, player, Quat::IDENTITY);
    (eye != PVec3::ZERO).then_some(eye)
}

/// port: BaseMountable.EyePositionForPlayer — `GetEyeOverride().position` (the seat's
/// `eyePositionOverride`, else the seat) for its own rider, else zero. TODO: the
/// AttackHeliGunnerSeat / BasicCar overrides (they read `look_rot`).
#[crate::probe::hit]
pub fn eye_position_for_player(world: &World, this: Entity, player: Entity, _look_rot: Quat) -> PVec3 {
    if world.get::<crate::vehicle::mount::Mounted>(player).is_none_or(|m| m.seat != this) {
        return PVec3::ZERO;
    }
    let eye = world.get::<Networkable>(this).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.components.mount.as_ref()?.eye.map(|e| e.0));
    let (pos, rot) = world_frame(world, this);
    eye.map_or(pos, |e| pos + rot.rotate(e))
}
