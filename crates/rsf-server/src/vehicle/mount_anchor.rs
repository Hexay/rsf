//! Where a rider goes: the ideal seat for a mount request and each seat's mount anchor
//! (`super::mount` re-exports these).

use bevy_ecs::prelude::*;

use super::mount::mounted_on;
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::math::Vec3;

/// port: BaseVehicle.GetIdealMountPoint — the free seat nearest a metre ahead of the eyes (the
/// seat's position stands in for its mount anchor); a pinned mount names vanilla's seat type.
/// An owner-locked vehicle: none for a stranger outside the creator's team, driver seats only
/// for a creator without a team.
#[crate::probe::hit]
pub fn ideal_seat(world: &mut World, vehicle: Entity, player: Entity) -> Option<Entity> {
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let p = world.get::<Player>(player)?;
    let (fwd, userid) = (Vec3::forward_from_euler(p.view_angles), p.userid);
    let aim = rsf_physics::v3(eyes.x + fwd.x, eyes.y + fwd.y, eyes.z + fwd.z);
    let want = super::pins::pinned_seat(world, userid);
    let creator = world.get::<super::base_vehicle::owner::OwnerEntry>(vehicle).and_then(|o| o.creator).filter(|&c| world.get::<Player>(c).is_some());
    let is_creator = creator == Some(player);
    let creator_team = creator.is_some_and(|c| crate::teams::current_team(world, c) != 0);
    if let Some(c) = creator.filter(|_| !is_creator)
        && super::base_vehicle::only_owner_accessible(world, vehicle)
    {
        let cid = crate::teams::userid(world, c);
        let team = crate::teams::current_team(world, player);
        if crate::teams::find(world, team).is_none_or(|t| !t.members.contains(&cid)) {
            return None;
        }
    }
    let restrained = crate::entity::player_flags::is_restrained(world, player);
    let mut free: Vec<Entity> = super::engine::car::seats(world, vehicle);
    free.retain(|&s| mounted_on(world, s).is_none() && !(restrained && super::is_driver_seat(world, vehicle, s)));
    let is_pinned = |s: Entity| world.get::<Networkable>(s).map(|n| n.prefab_id) == want;
    let any_pinned = free.iter().any(|&s| is_pinned(s));
    let replaying = super::pins::replaying(world);
    // Vanilla's pick (replay: only for a mount it made), and the nearest seat of the pinned type where that isn't one.
    let (mut best, mut best_d) = (None, f32::INFINITY);
    let (mut pinned, mut pinned_d) = (None, f32::INFINITY);
    let mut owner_locked = None;
    for s in free {
        let d = crate::math::unity::distance_v(anchor_position(world, s), aim);
        let open = d <= best_d
            && (!replaying || want.is_some())
            && !super::clipping::is_seat_clipping(world, vehicle, s)
            && super::seats::swap::is_seat_visible(world, vehicle, s, player);
        let near = replaying && d <= pinned_d && (!any_pinned || is_pinned(s));
        if !open && !near {
            continue;
        }
        // Gotcha: vanilla calls OnlyOwnerAccessible per seat reaching this check, in its
        // allMountPoints order; ours visits seats in another order, so it asks once (the traces agree)
        let locked = *owner_locked.get_or_insert_with(|| super::base_vehicle::only_owner_accessible(world, vehicle));
        if locked && is_creator && !creator_team && !super::is_driver_seat(world, vehicle, s) {
            continue;
        }
        if open {
            (best, best_d) = (Some(s), d);
        }
        if near {
            (pinned, pinned_d) = (Some(s), d);
        }
    }
    best.filter(|&s| !any_pinned || is_pinned(s)).or(pinned)
}

/// A seat's world pose: a child's pose is local to its parent.
pub(crate) fn seat_frame(world: &World, seat: Entity) -> (rsf_physics::Vec3, rsf_physics::Quat) {
    crate::entity::bounds::world_frame(world, seat)
}

/// port: BaseMountable.GetMountedPosition — the mount anchor (a gun's node chain, else
/// components.json), else the seat.
#[crate::probe::hit]
pub fn anchor_position(world: &World, seat: Entity) -> rsf_physics::Vec3 {
    if let Some(a) = super::ballista::pose::anchor_position(world, seat) {
        return a;
    }
    let (p, q) = seat_frame(world, seat);
    match super::prefab(world, seat).and_then(|i| i.components.mount.as_ref()?.anchor) {
        Some((a, _)) => p + q.rotate(a),
        None => p,
    }
}

/// `mountAnchor.rotation` (a gun's node chain, else components.json), else the seat's: a `RepositionPerFrame` rider's.
pub fn anchor_rotation(world: &World, seat: Entity) -> rsf_physics::Quat {
    if let Some(q) = super::ballista::pose::mount_anchor_rotation(world, seat) {
        return q;
    }
    let (_, q) = seat_frame(world, seat);
    match super::prefab(world, seat).and_then(|i| i.components.mount.as_ref()?.anchor) {
        Some((_, r)) => crate::math::unity::mul(q, r),
        None => q,
    }
}
