//! `CH47ReinforcementListener` (the oil rigs' `ReinforcementsListener`): a hack started within
//! its broadcast range calls a landing CH47 to the closest landing zone.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

/// port: CH47ReinforcementListener.OnEntityMessage — `listenString` → `Call`, from
/// `BaseEntity.BroadcastEntityMessage(msg, 20, 257)` (Vis.Entities order: ours by net id).
#[crate::probe::hit]
pub fn entity_message(world: &mut World, from: PVec3, msg: &str) {
    for e in crate::weapons::explosive::radius::vis_entities(world, from, 20.0, 257) {
        if !crate::events::is(world, e, "CH47ReinforcementListener") {
            continue;
        }
        let field = |n: &str| crate::events::raw_field(world, e, n);
        if field("listenString").and_then(|v| v.as_str().map(str::to_owned)).as_deref() != Some(msg) {
            continue;
        }
        let path = field("heliPrefab").and_then(|v| v.as_str().map(str::to_owned));
        let dist = field("startDist").and_then(|v| v.as_f64()).unwrap_or(300.0) as f32;
        let at = crate::entity::bounds::position(world, e).unwrap_or_default();
        if let Some(path) = path {
            try_call(world, &path, at, dist);
        }
    }
}

/// port: CH47ReinforcementListener.TryCall — at the closest landing zone's height, `startDist`
/// out from it away from the world's centre, landing there (`SetLandingTarget`).
#[crate::probe::hit]
pub fn try_call(world: &mut World, path: &str, ours: PVec3, start_dist: f32) -> bool {
    let Some(zone) = super::brain::closest_landing_zone(world, ours) else { return false };
    let z = zone.position;
    let dir = rsf_physics::math::unity::normalized_managed(v3(z.x, 0.0, z.z));
    let mut at = z + dir * start_dist;
    at.y = z.y;
    let Some(e) = crate::events::spawn(world, path, crate::math::Vec3::new(at.x, at.y, at.z)) else { return false };
    super::with_ch47(world, e, |_, h| {
        h.should_land = true;
        h.landing_target = z;
        h.num_crates = 0;
    })
    .is_some()
}
