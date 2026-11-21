//! Server-side mounts of NPCs: no RPC, no checks (`spawn_group::boat`'s scientists).

use bevy_ecs::prelude::*;

use super::mount::{anchor_position, mount_player, mounted_on};

/// port: BaseMountable.AttemptMount(BasePlayer,bool) — `doMountChecks` false: onto a free seat's anchor.
#[crate::probe::hit]
pub fn attempt_mount_unchecked(world: &mut World, player: Entity, seat: Entity) {
    if mounted_on(world, seat).is_some() {
        return;
    }
    let at = anchor_position(world, seat).into();
    mount_player(world, player, seat, at);
}

/// The mountable's `mountAnchor` in world space (`BaseMountable.mountAnchor.position`).
pub fn mount_anchor(world: &World, e: Entity) -> crate::math::Vec3 {
    anchor_position(world, e).into()
}
