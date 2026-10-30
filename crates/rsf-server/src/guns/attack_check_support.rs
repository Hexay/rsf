//! The ProjectileHack check's report types and helpers.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::entity::Networkable;
use crate::entity::groups::Groups;
use crate::entity::player::Player;
use crate::guns::verify::log;
use crate::truth::StringPool;

/// The client's report and the server's re-simulation of the flight up to it.
pub struct Report {
    /// `clamp(travelTime, fired.travelTime, 8)`.
    pub travel: f32,
    pub hit_velocity: PVec3,
    pub hit_distance: f32,
}

/// Where the server's simulation put the projectile at the hit.
pub struct Simulated {
    pub position: PVec3,
    pub velocity: PVec3,
    pub partial_time: f32,
}

/// `Projectile.WaterMaterialID()`.
pub fn is_water(world: &World, material: u32) -> bool {
    material != 0 && material == world.resource::<StringPool>().get("Water")
}

pub(super) fn fail(valid: &mut bool, why: String) {
    log("ProjectileHack", &why);
    *valid = false;
}

/// `net.subscriber.IsSubscribed(hitEntity.net.group)`.
pub(super) fn subscribed(world: &World, player: Entity, target: Entity) -> bool {
    let (Some(conn), Some(g)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(target).and_then(|n| n.group),
    ) else {
        return true;
    };
    world.resource::<Groups>().subscribers(g).contains(&conn)
}
