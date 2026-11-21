//! SamSite.FixedUpdate: lead the target by the rocket's flight time, then pose the yaw/pitch.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::scan::{self, eye, live_target, target_type};
use super::{Sam, targets, time};
use crate::math::mathf::{inverse_lerp_exact, lerp_exact};
use crate::math::unity as u;

/// The yaw / pitch transforms' local rotations as FixedUpdate last wrote them.
#[derive(Component, Debug, Clone, Copy)]
pub struct Pose {
    pub yaw: Quat,
    pub pitch: Quat,
}

/// `projectileTest`'s `ServerProjectile.speed`.
pub fn rocket_speed(world: &World, e: Entity) -> f32 {
    let path = super::field_str(world, e, "projectileTest");
    let id = path.and_then(|p| world.resource::<crate::truth::Prefabs>().id_of(&p));
    let speed = id.and_then(|id| world.get_resource::<crate::combat::data::CombatData>()?.explosives.get(&id)?.server_projectile.as_ref().map(|s| s.speed));
    speed.unwrap_or(0.0)
}

/// `BaseMountable.ConvertVector`: each angle into [−180, 180].
fn convert_vector(v: Vec3) -> Vec3 {
    let c = |a: f32| if a > 180.0 { a - 360.0 } else if a < -180.0 { a + 360.0 } else { a };
    v3(c(v.x), c(v.y), c(v.z))
}

/// Every SAM's FixedUpdate, in net id order.
pub fn fixed_update(world: &mut World) {
    let mut sams: Vec<(u64, Entity)> =
        crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable), With<Sam>, _>(world, |q, w| q.iter(w).map(|(e, n)| (n.id.0, e)).collect());
    sams.sort_unstable();
    for (_, e) in sams {
        fixed_update_one(world, e);
    }
}

/// port: SamSite.FixedUpdate
#[crate::probe::hit]
pub fn fixed_update_one(world: &mut World, e: Entity) {
    let Some(old) = world.get::<Sam>(e).map(|s| s.current_aim_dir) else { return };
    let mut aim = old;
    if let Some(t) = live_target(world, e).filter(|_| scan::is_powered(world, e)) {
        let ty = target_type(world, t);
        let speed = rocket_speed(world, e) * ty.map_or(1.0, |t| t.speed_multiplier);
        let eye = eye(world, e);
        let c = targets::center_point(world, t);
        let v = targets::world_velocity(world, t);
        let dist = u::magnitude(c - eye);
        let mut flight = dist / speed;
        let mut a = c + v * flight;
        flight = u::magnitude(a - eye) / speed;
        a = c + v * flight;
        if u::magnitude(v) > 0.1 && ty.is_some_and(|t| t.apply_aim_error) {
            let wobble = (f64::from(time(world) * 3.0).sin() as f32) * (1.0 + flight * 0.5);
            a = a + u::normalized_v(v) * wobble;
        }
        aim = u::normalized_v(a - eye);
        if let Some(mut s) = world.get_mut::<Sam>(e) {
            s.current_aim_dir = aim;
        }
        if dist > ty.map_or(0.0, |t| t.scan_radius) {
            scan::clear_target(world, e);
        }
    }
    let pose = pose_for(world, e, aim);
    world.entity_mut(e).insert(pose);
    if aim != old {
        crate::deployable::ctx::update(world, e);
    }
}

/// FixedUpdate's yaw / pitch local rotations for `aim` (pitch keeps its current x, y).
pub fn pose_for(world: &World, e: Entity, aim: Vec3) -> Pose {
    let (_, rot) = crate::entity::bounds::world_frame(world, e);
    let up = u::rotate(rot, Vec3::UP);
    let euler = convert_vector(u::euler_angles(u::look_rotation(aim, up)));
    let t = inverse_lerp_exact(0.0, 90.0, 0.0 - euler.x);
    let z = lerp_exact(15.0, -75.0, t);
    let rest = world.get::<super::rig::Rig>(e).map(|r| r.pitch_rest);
    let pitch_now = world.get::<Pose>(e).map(|p| p.pitch).or(rest).unwrap_or(Quat::IDENTITY);
    let pe = u::euler_angles(pitch_now);
    let store = crate::math::unity::transform::store;
    Pose { yaw: store(u::euler(v3(0.0, euler.y, 0.0))), pitch: store(u::euler(v3(pe.x, pe.y, z))) }
}
