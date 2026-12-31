//! The `AttemptMount` overrides of `Snowmobile`, `BaseSubmarine`, `Bike` and `CH47HelicopterAIController`: who is refused
//! and whom the driver's seat comes first for (`snowmobile.allowpassengeronly` is a static off by default).

use bevy_ecs::prelude::*;
use rsf_physics::v3;

use crate::physics::Physics;

/// `CanPlayerSeeMountPoint`'s layers: World | Construction.
const SEE_MASK: i32 = 2_162_688;

fn is(world: &World, vehicle: Entity, class: &str) -> bool {
    super::prefab(world, vehicle).is_some_and(|i| i.is(class))
}

/// Whether `vehicle`'s own `AttemptMount` never reaches the seat choice for `player`.
pub fn refuses(world: &World, vehicle: Entity, player: Entity) -> bool {
    if is(world, vehicle, "CH47HelicopterAIController") && !crate::events::ch47::controller_port::attempt_mount(world, player, true) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: CH47HelicopterAIController.AttemptMount");
        return true;
    }
    if (is(world, vehicle, "Snowmobile") || is(world, vehicle, "Bike")) && !can_see_mount_point(world, vehicle, player) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsMount: CanPlayerSeeMountPoint");
        // In a replay the recording decides (physics-precision risk), as for seat clipping.
        return !super::pins::replaying(world);
    }
    false
}

/// The seat a player asking to mount `vehicle` gets: `None` when `vehicle` is neither a snowmobile nor a submarine
/// (the generic choice applies), `Some(None)` when there is none.
pub fn seat(world: &mut World, vehicle: Entity, player: Entity) -> Option<Option<Entity>> {
    if !is(world, vehicle, "Snowmobile") && !is(world, vehicle, "BaseSubmarine") {
        return None;
    }
    if super::has_driver(world, vehicle) || crate::entity::player_flags::is_restrained(world, player) {
        return Some(super::mount::ideal_seat(world, vehicle, player));
    }
    let seats = super::seats_of(world, vehicle);
    let driver = seats.into_iter().find(|&s| super::is_driver_seat(world, vehicle, s));
    Some(driver.filter(|&s| super::mount::mounted_on(world, s).is_none()))
}

/// port: Bike.CanPlayerSeeMountPoint
/// port: Snowmobile.CanPlayerSeeMountPoint — 0.25 m capsules from the eyes to the mount anchor
/// and to 0.5 m above it, both clear of world and construction colliders.
#[crate::probe::hit]
fn can_see_mount_point(world: &World, vehicle: Entity, player: Entity) -> bool {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return true };
    let game = phys.game();
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let anchor = super::mount::anchor_position(world, vehicle);
    !game.check_capsule(eyes, anchor, 0.25, SEE_MASK, None)
        && !game.check_capsule(eyes, anchor + v3(0.0, 0.5, 0.0), 0.25, SEE_MASK, None)
}
