//! A player's `transform.rotation` under a parent and after it: `SetParent(…, worldPositionStays: true)` keeps the world
//! rotation, a child turns with its parent, and only a new `transform.rotation` undoes it.
//! TODO(exact): the parent counts as one level (`world_frame`), not as its chain of Transforms.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};
use rsf_unity::unity::transform::{local, local_for_world, world_rotation};

use crate::entity::player::Player;

/// The world rotation a parent gives or gave `p`; `None`: its own yaw.
pub fn turned(world: &World, p: &Player) -> Option<Quat> {
    match p.parent {
        Some(par) => {
            let (at, q) = super::frame(world, par.entity);
            Some(world_rotation(&[local(at, q), local(par.local, par.turn)]))
        }
        None => p.turned,
    }
}

/// `localRotation` under `parent` of a player turned `rot` in the world.
pub(super) fn local_under(world: &World, parent: Entity, rot: Quat) -> Quat {
    let (at, q) = super::frame(world, parent);
    local_for_world(&[local(at, q), local(Vec3::ZERO, Quat::IDENTITY)], rot)
}

/// `transform.rotation = Quaternion.identity`
pub fn reset(world: &mut World, player: Entity) {
    let turn = super::of(world, player).map(|par| local_under(world, par.entity, Quat::IDENTITY));
    let Some(mut p) = world.get_mut::<Player>(player) else { return };
    p.transform_yaw = 0.0;
    p.turned = None;
    if let (Some(par), Some(turn)) = (p.parent.as_mut(), turn) {
        par.turn = turn;
    }
}
