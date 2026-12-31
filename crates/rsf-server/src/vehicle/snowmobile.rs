//! `Snowmobile.AttemptMount` and `BaseSubmarine.AttemptMount`: the driver's seat first; a snowmobile's only with a clear line
//! to the mount anchor (`snowmobile.allowpassengeronly` is a static off by default).

use bevy_ecs::prelude::*;
use rsf_physics::v3;

use crate::physics::Physics;

/// `CanPlayerSeeMountPoint`'s layers: Terrain | World.
const SEE_MASK: i32 = 2_162_688;

/// The seat a player asking to mount `vehicle` gets: `None` when `vehicle` is neither a snowmobile nor a submarine
/// (the generic choice applies), `Some(None)` when it refuses.
pub fn seat(world: &mut World, vehicle: Entity, player: Entity) -> Option<Option<Entity>> {
    let is = |t: &str| super::prefab(world, vehicle).is_some_and(|i| i.is(t));
    let snowmobile = is("Snowmobile");
    if !snowmobile && !is("BaseSubmarine") {
        return None;
    }
    // In a replay the recording decides (physics-precision risk), as for seat clipping.
    if snowmobile && !can_see_mount_point(world, vehicle, player) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: Snowmobile.CanPlayerSeeMountPoint");
        if !super::pins::replaying(world) {
            return Some(None);
        }
    }
    if super::has_driver(world, vehicle) || crate::entity::player_flags::is_restrained(world, player) {
        return Some(super::mount::ideal_seat(world, vehicle, player));
    }
    let seats = super::seats_of(world, vehicle);
    let driver = seats.into_iter().find(|&s| super::is_driver_seat(world, vehicle, s));
    Some(driver.filter(|&s| super::mount::mounted_on(world, s).is_none()))
}

/// port: Snowmobile.CanPlayerSeeMountPoint — 0.25 m capsules from the eyes to the mount anchor
/// and to 0.5 m above it, both clear of terrain and world colliders.
#[crate::probe::hit]
fn can_see_mount_point(world: &World, vehicle: Entity, player: Entity) -> bool {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return true };
    let game = phys.game();
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let anchor = super::mount::anchor_position(world, vehicle);
    !game.check_capsule(eyes, anchor, 0.25, SEE_MASK, None)
        && !game.check_capsule(eyes, anchor + v3(0.0, 0.5, 0.0), 0.25, SEE_MASK, None)
}
