//! BoatAI.AvoidObstacles: eight feelers round the boat, re-cast every 0.8 ± 0.1 s, each nearest
//! hit adding danger by its nearness.

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;
use rsf_physics::layers::layer;

use super::{Brain, context, pose};

/// `avoidance_update_interval` (server var, default).
const INTERVAL: f32 = 0.8;
/// FillRaycastCommands' query mask.
const MASK: i32 = 1_218_781_441;

/// port: BoatAI.AvoidObstacles — its jitter draw is BoatAI's isolated stream (tools/tap
/// RSF_DET_ISOLATE).
#[crate::probe::hit]
pub fn avoid_obstacles(world: &mut World, boat: Entity, b: &mut Brain) {
    let now = crate::determinism::start::time(world);
    let jitter = crate::rand::shared::isolated_range(world, "BoatAI", "BoatAI.AvoidObstacles", -0.1, 0.1);
    if now - b.avoidance >= INTERVAL + jitter {
        b.avoidance = now;
        cast_feelers(world, boat, b);
    }
    let reach = b.fields.awareness_distance;
    for (i, hit) in b.feelers.iter().enumerate() {
        if let Some(d) = hit {
            b.ctx.danger(context::directions()[i], crate::math::mathf::clamp01((1.0 - f64::from(*d) / f64::from(reach)) as f32), 0);
        }
    }
}

/// port: BoatAI.FillRaycastCommands — `new QueryParameters(mask)`: triggers count (`UseGlobal`).
/// port: BoatAI.ProcessHits — the nearest hit per feeler that is neither the BoatAI nor under the boat's root.
/// TODO(exact): a Trigger-layer collider tagged `BoatAIAvoid` counts too (the library holds no tags), and
/// RaycastCommand keeps 8 hits a feeler.
#[crate::probe::hit]
fn cast_feelers(world: &mut World, boat: Entity, b: &mut Brain) {
    let from = pose(world, boat).0;
    let Some(ph) = world.get_resource::<crate::physics::Physics>() else { return };
    let filter = QueryFilter { hit_triggers: true, ..QueryFilter::mask(MASK) };
    let mut hits = Vec::new();
    b.feelers = context::directions().map(|dir| {
        hits.clear();
        ph.world.raycast_all(from, dir, b.fields.awareness_distance, &filter, &mut hits);
        hits.iter().filter(|h| h.layer != layer::TRIGGER && !own(world, boat, b.ai, h)).map(|h| h.distance).reduce(f32::min)
    });
}

fn own(world: &World, boat: Entity, ai: Entity, h: &rsf_physics::Hit) -> bool {
    let Some(mut e) = crate::events::heli::targets::hit_entity(world, h) else { return false };
    if e == ai {
        return true;
    }
    for _ in 0..8 {
        match crate::entity::bounds::parent_entity(world, e) {
            Some(p) => e = p,
            None => break,
        }
    }
    e == boat
}
