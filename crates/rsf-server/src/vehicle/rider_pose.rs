//! A mounted player's pose as vanilla holds it (`BaseMountable.MountPlayer`, `MountedPlayerSync`):
//! a `Parent` seat's rider is the seat's child at its origin (identity rotation); a
//! `RepositionPerFrame` rider keeps the parent it stood on, if any, with the mount anchor's rotation. Ours
//! parents no rider to its seat (`Mounted`) and answers the saves from here.

use bevy_ecs::prelude::*;
use rsf_physics::Quat;

use super::{Mounted, anchor_rotation, parent_seat};
use crate::entity::Networkable;
use crate::entity::network::send_network_update_immediate;
use crate::math::Vec3;

/// The pose one `SetParent(…, worldPositionStays, sendImmediate)` send carries.
#[derive(Component, Clone, Copy)]
enum Reparenting {
    /// mounting: parented, the player still where it stood (seat-local)
    To(Vec3),
    /// dismounting: unparented, still mounted
    Away,
}

/// `parentEntity` and `transform.localPosition` of a `Parent` seat's rider.
pub fn network_parent(world: &World, player: Entity) -> Option<(u64, Vec3)> {
    let local = match world.get::<Reparenting>(player) {
        Some(Reparenting::Away) => return None,
        Some(Reparenting::To(l)) => *l,
        None => Vec3::ZERO,
    };
    let uid = world.get::<Networkable>(parent_seat(world, player)?)?.id.0;
    Some((uid, local))
}

/// MountPlayer's `SetParent(seat, worldPositionStays: true, sendImmediate: true)`, before the
/// rider is moved onto the seat.
pub fn send_parented(world: &mut World, player: Entity) {
    let (Some(seat), Some(at)) = (parent_seat(world, player), world.get::<crate::entity::Transform>(player).map(|t| t.position)) else { return };
    let (p, q) = super::super::mount_anchor::seat_frame(world, seat);
    let local = q.rotate_inv(rsf_physics::Vec3::from(at) - p).into();
    crate::determinism::spawnlog::parented(world, player, Some(seat));
    send_with(world, player, Reparenting::To(local));
}

/// DismountPlayer's `SetParent(null, worldPositionStays: true, sendImmediate: true)`.
pub fn send_unparented(world: &mut World, player: Entity) {
    if parent_seat(world, player).is_some() {
        crate::determinism::spawnlog::parented(world, player, None);
        send_with(world, player, Reparenting::Away);
    }
}

fn send_with(world: &mut World, player: Entity, r: Reparenting) {
    world.entity_mut(player).insert(r);
    send_network_update_immediate(world, player);
    crate::entity::held_children::send_children_network_update_immediate(world, player);
    world.entity_mut(player).remove::<Reparenting>();
}

/// Where a rider stands: a `Parent` seat's at the seat's origin (`localPosition` 0), else at `anchor`.
pub fn seated_position(world: &World, player: Entity, anchor: Vec3) -> Vec3 {
    match parent_seat(world, player) {
        Some(seat) => super::super::mount_anchor::seat_frame(world, seat).0.into(),
        None => anchor,
    }
}

/// MountPlayer's `OverrideViewAngles(mountAnchor.rotation.eulerAngles)`. Gotcha: a seat on a bone
/// (horse saddle, bike) is skipped: ours doesn't animate the bone, so its anchor's roll is bogus.
pub fn face_anchor(world: &mut World, player: Entity, seat: Entity) {
    if on_bone(world, seat) {
        return;
    }
    let view = crate::math::unity::euler_angles(anchor_rotation(world, seat)).into();
    crate::entity::player_pins::override_view_angles(world, player, view);
}

fn on_bone(world: &World, seat: Entity) -> bool {
    world.get::<crate::weapons::world_object::Parented>(seat).is_some_and(|p| p.bone != 0)
}

/// Gotcha: vanilla's is the last `MountedPlayerSync`'s; ours reads the anchor now, except where a vector's recorded one
/// is held (`vector::scope`).
fn held_by_anchor(world: &World, player: Entity, seat: Entity) -> Quat {
    // not `held_rotation`: a loaded rider's `RestoredEuler` is older than its seat's pose
    world.get::<crate::entity::bounds::StoredRotation>(player).map_or_else(|| anchor_rotation(world, seat), |s| s.q)
}

/// `transform.rotation` of a rider: a `Parent` seat's own, else the anchor's.
/// TODO(exact): a saddle's bone stands at rest; vanilla's `serverLegsAnimator` turns it (0.4° to 0.9° in three recorded
/// poses). `rsf_vehicle::legs` has the port, nothing runs it per frame.
pub fn world_rotation(world: &World, player: Entity) -> Option<Quat> {
    let seat = world.get::<Mounted>(player)?.seat;
    world.get_entity(seat).ok()?;
    Some(match parent_seat(world, player) {
        Some(seat) => super::super::mount_anchor::seat_frame(world, seat).1,
        None => held_by_anchor(world, player, seat),
    })
}

/// `transform.localRotation.eulerAngles` of a rider: identity under a `Parent` seat, else the anchor's rotation.
pub fn local_rotation(world: &World, player: Entity) -> Option<Vec3> {
    let seat = world.get::<Mounted>(player)?.seat;
    if parent_seat(world, player).is_some() {
        return Some(Vec3::ZERO);
    }
    let q = held_by_anchor(world, player, seat);
    // a player who sat down aboard is still the vessel's child
    let q = crate::parent::of(world, player).map_or(q, |par| {
        crate::math::unity::mul(crate::math::unity::inverse(crate::parent::frame(world, par.entity).1), q)
    });
    Some(crate::math::unity::euler_angles(q).into())
}
