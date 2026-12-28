//! `BaseMountable.AttemptMount`'s `doMountChecks`: the way to the anchor, a place to get off, the anchor's distance.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::mount::anchor_position;
use crate::math::unity;

/// The layers of the way to the mount anchor.
const LOS_MASK: i32 = 1_218_519_297;

/// The first check that refuses `player`, in vanilla's order.
pub(super) fn refusal(world: &mut World, player: Entity, seat: Entity) -> Option<&'static str> {
    if !sees_anchor(world, player, seat) {
        return Some("checkPlayerLosOnMount");
    }
    if !super::dismount_pos::has_valid_dismount_position(world, seat) {
        return Some("HasValidDismountPosition");
    }
    (!near_anchor(world, player, seat)).then_some("maxMountDistance")
}

/// `checkPlayerLosOnMount`: no entity but the seat and its vehicle between the player's eyes and the anchor.
fn sees_anchor(world: &World, player: Entity, seat: Entity) -> bool {
    let Some(offset) = los_offset(world, seat) else { return true };
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return true };
    let eyes = crate::entity::player_eyes::eyes_position(world, player);
    let up = crate::entity::bounds::world_frame(world, seat).1.rotate(Vec3::UP);
    let to = anchor_position(world, seat) + up * offset;
    let mut hits = Vec::new();
    let (dir, len) = (unity::normalized_v(to - eyes), unity::distance_v(eyes, to));
    phys.game().trace_all_unordered(eyes, dir, 0.25, len, LOS_MASK, None, &mut hits);
    let index = &world.resource::<crate::entity::NetIndex>().0;
    let vehicle = super::base_vehicle::vehicle_parent(world, seat);
    hits.iter()
        .filter_map(|h| index.get(&crate::entity::NetId(h.owner)).copied())
        .all(|e| e == seat || Some(e) == vehicle)
}

/// `antihack.check_mount_distance`: 1 (default) only seats with `checkPlayerLosOnMount`, 2 all.
fn near_anchor(world: &World, player: Entity, seat: Entity) -> bool {
    let level = crate::conn::convars::int(world, "antihack.check_mount_distance", 1);
    if level < 1 || (level < 2 && los_offset(world, seat).is_none()) {
        return true;
    }
    let reach = |e| super::prefab(world, e).and_then(|i| i.fields.vehicle.as_ref().map(|v| v.max_mount_distance));
    let own = reach(seat).unwrap_or(0.0);
    let parent = crate::entity::networkable_port::get_parent_entity(world, seat).filter(|&p| super::mount::is_mountable(world, p));
    let max = parent.and_then(reach).map_or(own, |p| own.max(p));
    super::mountable_port::get_distance_from_mount_anchor(world, seat, player) <= max
}

/// `mountLOSVertOffset` of a seat with `checkPlayerLosOnMount`.
fn los_offset(world: &World, seat: Entity) -> Option<f32> {
    super::prefab(world, seat)?.fields.vehicle.as_ref()?.mount_los
}
