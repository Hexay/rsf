//! `HotAirBalloon.FixedUpdate`'s buoyancy, lift and wind (`rsf_vehicle::balloon_lift`) on the balloon's PhysX body, and
//! `DecayTick`'s push.
//! TODO(exact): `triggerMovePos` under a sinking balloon (lifts whom `triggerHurt` spares), its pilot as the initiator of
//! `triggerHurt`'s damage (`GetPlayerDamageInitiator`); `ClearOwnerEntry` outside the safe area.

use bevy_ecs::prelude::*;
use rsf_physics::rigid::force_at_position;
use rsf_physics::{QueryFilter, Quat, Vec3, v3};
use rsf_unity::arr::{V3, arr, scale, vec3};
use rsf_unity::unity::transform::{Local, store, world_position};
use rsf_vehicle::balloon::Balloon;
use rsf_vehicle::balloon_lift::{Around, GROUND_REACH, buoyancy, lift};

use super::{Scene, push};
use crate::conn::convars;
use crate::entity::Networkable;
use crate::item_physics::FIXED_DT;
use crate::truth::Prefabs;

/// `PxForceMode`
const FORCE: u32 = 0;
/// The ground's SphereCast.
const MASK: i32 = 1_218_511_105;
const RADIUS: f32 = 1.5;
const G: f32 = 9.81;

/// `buoyancyPoint.position` of the body `id`.
fn point(world: &World, e: Entity, id: u32) -> Option<Vec3> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let local = world.resource::<Prefabs>().field_poses.get(prefab, "buoyancyPoint")?.position;
    let f = super::boat_forces::frame(world, id)?;
    let level = |position: Vec3, rotation| Local { position, rotation, scale: Vec3::ONE };
    Some(world_position(&[level(f.p, store(f.q)), level(local, Quat::IDENTITY)]))
}

fn add_at(world: &mut World, id: u32, force: V3, at: Vec3) {
    let Some(frame) = super::boat_forces::frame(world, id) else { return };
    if let Some(f) = force_at_position(&frame, vec3(force), at)
        && let Some(mut s) = world.get_non_send_mut::<Scene>()
    {
        s.world.add_force_torque(id, arr(f.force), arr(f.torque), FORCE);
    }
}

/// The step from `currentBuoyancy` on, `on` = `IsOn()` after the scope's engine stop; nothing for one PhysX doesn't hold.
pub fn fixed_update(world: &mut World, e: Entity, b: &mut Balloon, on: bool) {
    let Some(body) = push::body(world, e) else { return };
    let health = crate::combat::health_port::health_fraction(world, e);
    buoyancy(b, on, health, FIXED_DT);
    if b.inflation <= 0.0 {
        return;
    }
    let fields = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.fields.vehicle.as_ref()?.balloon);
    let (Some(fields), Some(at), Some(root)) = (fields, point(world, e, body.id), super::boat_forces::frame(world, body.id)) else { return };
    let below = QueryFilter { hit_triggers: true, ..QueryFilter::mask(MASK) };
    let over = v3(root.p.x, root.p.y + 2.0, root.p.z);
    let ground = world.get_resource::<crate::physics::Physics>().and_then(|p| p.world.spherecast(over, v3(0.0, -1.0, 0.0), RADIUS, GROUND_REACH, &below));
    let around = Around {
        mass: body.mass,
        health_fraction: health,
        point_y: at.y,
        terrain: terrain(world, root.p),
        surface: crate::events::ch47::water_or_terrain_surface(world, at),
        ground: ground.map(|h| h.distance),
        ceiling: convars::float(world, "hotairballoon.serviceceiling", 175.0),
        minimum_terrain: convars::float(world, "hotairballoon.minimumaltitudeterrain", 25.0),
    };
    let forces = lift(b, &fields, &around, FIXED_DT);
    push::wake(world, e, &body);
    for f in forces.at_point {
        add_at(world, body.id, f, at);
    }
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.add_force_torque(body.id, forces.push, [0.0; 3], FORCE);
    }
}

/// `TerrainMeta.HeightMap.GetHeight`
fn terrain(world: &World, at: Vec3) -> f32 {
    world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(at.x, at.z))
}

/// `DecayTick`'s two forces on a stuck inflated balloon, `sphere` = `Random.onUnitSphere`.
pub fn decay_push(world: &mut World, e: Entity, sphere: V3) {
    let Some(body) = push::body(world, e) else { return };
    let Some(at) = point(world, e, body.id) else { return };
    push::wake(world, e, &body);
    add_at(world, body.id, scale(scale([0.0, G, 0.0], body.mass), 20.0), at);
    add_at(world, body.id, scale([sphere[0], 0.0, sphere[2]], 20.0), at);
}
