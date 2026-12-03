//! LaserDetector's `CanSee` for rsf-io's VisibilityCheck (its beam trigger: `io::detector`).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::detector::DetectorTriggers;
use crate::entity::bounds::{position, rotation_of};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::unity;
use crate::physics::Physics;

/// `TraceAll`'s layers, `| myTrigger.InterestLayers`.
const TRACE_LAYERS: i32 = 0x48A1_2101;

/// `GamePhysics.TraceAll` ignoring the detector: each hit's entity, nearest first.
fn trace(world: &World, e: Entity, me: u64, from: Vec3, dir: Vec3, radius: f32, len: f32) -> Vec<Option<Entity>> {
    let mut hits = Vec::new();
    let Some(mine) = crate::entity::trigger_port::prefab_layers(world, e, super::detector::MY_TRIGGER) else { return Vec::new() };
    let layers = TRACE_LAYERS | mine;
    world.resource::<Physics>().game().trace_all_unordered(from, dir, radius, len, layers, Some(me), &mut hits);
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let index = &world.resource::<NetIndex>().0;
    hits.iter().map(|h| (h.owner != 0).then(|| index.get(&NetId(h.owner)).copied()).flatten()).collect()
}

/// port: LaserDetector.CanSee — the first entity a 0.12 m sweep down the beam hits; a vehicle
/// faster than 5 m/s also by a 0.25 m sweep to where it is a fixed step ahead.
#[crate::probe::hit]
pub fn can_see(world: &World, e: Entity, target: Entity) -> bool {
    let (Some(p), Some(me)) = (position(world, e), world.get::<Networkable>(e).map(|n| n.id.0)) else { return false };
    let fwd = rotation_of(world, e).rotate(v3(0.0, 0.0, 1.0));
    let from = p + fwd * 0.25;
    if let Some(first) = trace(world, e, me, from, fwd, 0.12, 12.0).into_iter().flatten().next() {
        return first == target;
    }
    if !crate::deployable::ctx::is(world, target, "BaseVehicle") {
        return false;
    }
    let v = crate::vehicle::base_vehicle::local_velocity_server(world, target);
    if unity::magnitude(v) <= 5.0 {
        return false;
    }
    let Some(at) = position(world, target) else { return false };
    let dir = unity::normalized_v(at + v * crate::guns::update::FIXED_DELTA - from);
    trace(world, e, me, from, dir, 0.25, 20.0).into_iter().any(|h| h == Some(target))
}

/// LaserDetector.VisibilityCheck's loop: `None` while its trigger is empty.
pub fn sees(world: &World, ents: &super::Ents, id: u64) -> Option<bool> {
    let &e = ents.get(&id)?;
    let inside = world.get_resource::<DetectorTriggers>()?.0.get(&id).filter(|v| !v.is_empty())?.clone();
    let index = &world.resource::<NetIndex>().0;
    Some(inside.iter().filter_map(|i| index.get(&NetId(*i)).copied()).any(|t| can_see(world, e, t)))
}
