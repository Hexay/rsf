//! The MLRS's aim: `Ballistics.GetAimToTarget` / `TryGetPhysicsProjectileHitPos`, the rotators'
//! euler getters and setters, `HitPosToRotation` and `SetUserTargetHitPos`. Float expressions are
//! evaluated wide and narrowed at each store, as Mono does (`math::mathf`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::Mlrs;
use crate::math::mathf;
use crate::math::unity::{self as u, FORWARD, transform};
use crate::math::unity::transform::Local;
use crate::physics::Physics;

/// `Physics.gravity.y`.
pub const GRAVITY_Y: f32 = -9.81;
/// `Ballistics.NextRayHitSomething`'s Linecast mask.
const HIT_MASK: i32 = 1_084_293_393;
const RAD2DEG: f32 = 57.29578;
const UP: Vec3 = v3(0.0, 1.0, 0.0);

fn wide(v: f32) -> f64 {
    f64::from(v)
}

/// `Mathf.Sqrt`, `Mathf.Atan`, `Mathf.Sin`, `Mathf.Cos`: through double.
fn sqrt(v: f32) -> f32 {
    wide(v).sqrt() as f32
}

/// port: Ballistics.ProjectileDistToGravity
#[crate::probe::hit]
fn dist_to_gravity(x: f32, y: f32, theta: f32, v: f32) -> f32 {
    let rad = (wide(theta) * wide(std::f32::consts::PI / 180.0)) as f32;
    let (sin2, cos) = ((wide((wide(2.0) * wide(rad)) as f32)).sin() as f32, wide(rad).cos() as f32);
    let (v, x, y) = (wide(v), wide(x), wide(y));
    let r = ((v * v * x * wide(sin2) - 2.0 * v * v * y * wide(cos) * wide(cos)) / (x * x)) as f32;
    if r.is_nan() || r < 0.01 { -GRAVITY_Y } else { r }
}

/// port: Ballistics.GetAimToTarget(Vector3,Vector3,float,float,float,float,out float) — (origin,
/// target, speed, maxAngle, idealGravity, minRange) → (aim direction, `requiredGravity`).
#[crate::probe::hit(vector = aim_to_target_vector)]
pub fn aim_to_target(origin: Vec3, target: Vec3, speed: f32, max_angle: f32, ideal_gravity: f32, min_range: f32) -> (Vec3, f32) {
    let mut gravity = ideal_gravity;
    let d = target - origin;
    let dist = sqrt((wide(d.x) * wide(d.x) + wide(d.z) * wide(d.z)) as f32);
    let y = d.y;
    let (s, g, x) = (wide(speed), wide(gravity), wide(dist));
    let root = sqrt((s * s * s * s - g * (g * (x * x) + 2.0 * wide(y) * s * s)) as f32);
    let atan = wide(((s * s + wide(root)) / (g * x)) as f32).atan() as f32;
    let angle = (wide(atan) * wide(RAD2DEG)) as f32;
    let mut theta = mathf::clamp(angle, 0.0, 90.0);
    if angle.is_nan() {
        theta = 45.0;
        gravity = dist_to_gravity(dist, y, theta, speed);
    } else if angle > max_angle {
        theta = max_angle;
        gravity = dist_to_gravity(mathf::max(dist, min_range), y, theta, speed);
    }
    let mut flat = u::normalized_v(d);
    flat.y = 0.0;
    let axis = cross(flat, UP);
    (u::rotate(u::angle_axis(theta, axis), flat), gravity)
}

/// Vanilla's ret is the direction; `requiredGravity` is an out arg.
fn aim_to_target_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::FromProbe;
    let mut cx = crate::vector::Cx::new(world, v);
    let (origin, target) = (Vec3::from_probe(&mut cx, "origin")?, Vec3::from_probe(&mut cx, "target")?);
    let [speed, max_angle, ideal, min_range] = ["speed", "maxAngle", "idealGravity", "minRange"].map(|k| f32::from_probe(&mut cx, k));
    let (aim, _) = aim_to_target(origin, target, speed?, max_angle?, ideal?, min_range?);
    Ok(crate::vector::ret_json(world, Some(crate::probe::V::from(aim))))
}

/// port: Vector3.Cross
#[crate::probe::hit]
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    let (ax, ay, az, bx, by, bz) = (wide(a.x), wide(a.y), wide(a.z), wide(b.x), wide(b.y), wide(b.z));
    v3((ay * bz - az * by) as f32, (az * bx - ax * bz) as f32, (ax * by - ay * bx) as f32)
}

/// Root → hRotator → vRotator → FiringPoint, with the rotators' stored local rotations.
pub fn chain(world: &World, e: Entity, m: &Mlrs, depth: usize) -> Vec<Local> {
    let mut c = crate::vehicle::ballista::pose::entity_chain(world, e);
    let d = &m.def;
    let nodes = [(d.h_pos, m.h_local), (d.v_pos, m.v_local), (d.fire_pos, d.fire_rot)];
    c.extend(nodes.iter().take(depth).map(|&(p, q)| Local { position: p, rotation: q, scale: Vec3::ONE }));
    c
}

/// `HRotation` get: `hRotator.eulerAngles.y`.
pub fn h_rotation(world: &World, e: Entity, m: &Mlrs) -> f32 {
    u::euler_angles(transform::world_rotation(&chain(world, e, m, 1))).y
}

/// `HRotation` set: the world euler with `y` replaced, stored back as the local rotation.
pub fn set_h_rotation(world: &World, e: Entity, m: &mut Mlrs, value: f32) {
    let c = chain(world, e, m, 1);
    let mut eul = u::euler_angles(transform::world_rotation(&c));
    eul.y = value;
    m.h_local = transform::local_for_world(&c, u::euler(eul));
}

/// `VRotation` get: `vRotator.localEulerAngles.x`.
pub fn v_rotation(m: &Mlrs) -> f32 {
    u::euler_angles(m.v_local).x
}

/// `VRotation` set: clamped into `[-vRotMax, 0]` or `[360 - vRotMax, 360]`; 0 leaves x as it is.
pub fn set_v_rotation(m: &mut Mlrs, value: f32) {
    let mut eul = u::euler_angles(m.v_local);
    if value < 0.0 {
        eul.x = mathf::clamp(value, -m.def.v_rot_max, 0.0);
    } else if value > 0.0 {
        eul.x = mathf::clamp(value, (wide(360.0) - wide(m.def.v_rot_max)) as f32, 360.0);
    }
    m.v_local = transform::store(u::euler(eul));
}

/// `firingPoint.position`, `firingPoint.forward`, `firingPoint.rotation`.
pub fn firing_point(world: &World, e: Entity, m: &Mlrs) -> (Vec3, Vec3, Quat) {
    let c = chain(world, e, m, 3);
    let rot = transform::world_rotation(&c);
    (transform::world_position(&c), u::rotate(rot, FORWARD), rot)
}

/// port: MLRS.HitPosToRotation — (hRot, vRot, g).
#[crate::probe::hit]
pub fn hit_pos_to_rotation(world: &World, e: Entity, m: &Mlrs, hit: Vec3) -> (f32, f32, f32) {
    let (origin, _, _) = firing_point(world, e, m);
    let d = &m.def;
    let (aim, g) = aim_to_target(origin, hit, d.rocket_speed, d.v_rot_max, d.rocket_base_gravity, d.min_range);
    let eul = u::euler_angles(u::look_rotation(aim, UP));
    ((wide(eul.y)) as f32, (wide(eul.x) - 360.0) as f32, g)
}

/// port: Ballistics.TryGetPhysicsProjectileHitPos(Vector3,Vector3,float,float,out Vector3,float,float,float,BaseNetworkable) — (origin, dir, speed, gravity, 2, 0.66, 128): the
/// position where the stepped arc first meets a collider (ours' physics).
#[crate::probe::hit]
pub fn physics_hit_pos(world: &World, owner: u64, origin: Vec3, dir: Vec3, speed: f32, gravity: f32) -> Vec3 {
    let mut pos = origin;
    let mut fwd = v3((wide(dir.x) * wide(speed)) as f32, (wide(dir.y) * wide(speed)) as f32, (wide(dir.z) * wide(speed)) as f32);
    let dt: f32 = if fwd.y > 0.0 { 2.0 } else { 0.66 };
    let phys = world.resource::<Physics>();
    let filter = rsf_physics::QueryFilter::mask(HIT_MASK);
    for _ in 0..=128 {
        let step = (wide(sqrt((wide(fwd.x) * wide(fwd.x) + wide(fwd.z) * wide(fwd.z)) as f32)) * wide(dt)) as f32;
        let rise = (wide(fwd.y) * wide(dt) + wide(gravity) * wide(dt) * wide(dt) * 0.5) as f32;
        let flat = u::normalized_v(v3(fwd.x, 0.0, fwd.z));
        // `XZ2D().normalized * num`: a stored Vector2
        let (dx, dz) = ((wide(flat.x) * wide(step)) as f32, (wide(flat.z) * wide(step)) as f32);
        let start = pos;
        pos = v3(pos.x + dx, (wide(pos.y) + wide(rise)) as f32, pos.z + dz);
        fwd.y = (wide(fwd.y) + wide(gravity) * wide(dt)) as f32;
        let seg = pos - start;
        if let Some(h) = phys.world.raycast(start, u::normalized_v(seg), u::magnitude(seg), &filter) {
            pos = h.point;
            if h.owner == 0 || h.owner != owner {
                return pos;
            }
            pos = v3((wide(pos.x) + wide(fwd.x)) as f32, (wide(pos.y) + wide(fwd.y)) as f32, (wide(pos.z) + wide(fwd.z)) as f32);
        }
    }
    pos
}

/// port: MLRS.SetUserTargetHitPos (server) — clamped to the terrain's extent, on the water or
/// terrain surface; `trueTargetHitPos` pushed out of the first safe zone it is within
/// `targetAreaRadius` of. Gotcha: vanilla zeroes its y once any safe zone exists.
#[crate::probe::hit]
pub fn set_user_target_hit_pos(world: &World, m: &mut Mlrs, mut p: Vec3) {
    if u::eq_v(m.user_target, p) {
        return;
    }
    let half = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.size as f32 * 0.5);
    p.x = mathf::clamp(p.x, -half, half);
    p.z = mathf::clamp(p.z, -half, half);
    p.y = crate::events::ch47::water_or_terrain_surface(world, p);
    m.user_target = p;
    m.true_target = p;
    let zones = world.get_resource::<crate::world::safe_zones::SafeZones>().map(|z| z.0.as_slice()).unwrap_or_default();
    for z in zones {
        let center = v3(z.center.x, 0.0, z.center.z);
        let r = (wide(z.radius) + wide(m.def.target_area_radius)) as f32;
        m.true_target.y = 0.0;
        let d = m.true_target - center;
        let dist = (wide(d.x) * wide(d.x) + wide(d.y) * wide(d.y) + wide(d.z) * wide(d.z)).sqrt() as f32;
        if dist < r {
            let n = u::normalized_v(d);
            let off = v3((wide(n.x) * wide(r)) as f32, (wide(n.y) * wide(r)) as f32, (wide(n.z) * wide(r)) as f32);
            m.true_target = center + off;
            m.true_target.y = crate::events::ch47::water_or_terrain_surface(world, m.true_target);
            break;
        }
    }
}
