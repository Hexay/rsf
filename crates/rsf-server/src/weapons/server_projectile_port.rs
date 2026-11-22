//! `ServerProjectile` base virtuals and swim (ServerProjectile.cs:36-60, 181-252). Breadth pass:
//! unwired; `weapons::server_projectile` holds the live movement.

use rsf_physics::Vec3 as PVec3;

use crate::math::mathf;
use crate::rand::Draw;

/// port: ServerProjectile.get_mask — `1237003025`.
#[crate::probe::hit]
pub fn mask() -> i32 {
    1_237_003_025
}

/// port: ServerProjectile.get_HasRangeLimit
#[crate::probe::hit]
pub fn has_range_limit() -> bool {
    true
}

/// `ServerProjectile`'s per-instance state.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ServerProjectileState {
    pub current_velocity: PVec3,
    pub impacted: bool,
    /// 0 until the first swimming step draws it.
    pub swim_random: f32,
}

/// port: ServerProjectile.get_CurrentVelocity
#[crate::probe::hit]
pub fn current_velocity(s: &ServerProjectileState) -> PVec3 {
    s.current_velocity
}

/// port: ServerProjectile.set_CurrentVelocity
#[crate::probe::hit]
pub fn set_current_velocity(s: &mut ServerProjectileState, v: PVec3) {
    s.current_velocity = v;
}

/// port: ServerProjectile.get_Impacted
#[crate::probe::hit]
pub fn impacted(s: &ServerProjectileState) -> bool {
    s.impacted
}

/// port: ServerProjectile.AddSwim — a sine wobble in local space, phased by a once-drawn
/// `Random.Range(0, 20)`; `inverse_dir` = `transform.InverseTransformDirection`.
#[crate::probe::hit]
pub fn add_swim(
    s: &mut ServerProjectileState,
    current_velocity: PVec3,
    swim_scale: PVec3,
    swim_speed: PVec3,
    time: f32,
    rng: &mut impl Draw,
    inverse_dir: impl FnOnce(PVec3) -> PVec3,
) -> PVec3 {
    let mut result = current_velocity;
    if swim_scale != PVec3::ZERO {
        if s.swim_random == 0.0 {
            s.swim_random = rng.range(0.0, 20.0);
        }
        let num = time + s.swim_random;
        let arg = |a: f32| (f64::from(num) * f64::from(a)) as f32;
        let x = (f64::from(mathf::sin(arg(swim_speed.x))) * f64::from(swim_scale.x)) as f32;
        let y = (f64::from(mathf::cos(arg(swim_speed.y))) * f64::from(swim_scale.y)) as f32;
        let z = (f64::from(mathf::sin(arg(swim_speed.z))) * f64::from(swim_scale.z)) as f32;
        let direction = inverse_dir(rsf_physics::v3(x, y, z));
        result = result + direction;
    }
    result
}

/// port: ServerProjectile.IsShootable — a collider's `ColliderInfo` must be `Shootable`; none
/// counts as shootable. `collider_info_shootable`: `None` = no `ColliderInfo`.
#[crate::probe::hit]
pub fn is_shootable(collider_info_shootable: Option<bool>) -> bool {
    collider_info_shootable.unwrap_or(true)
}

/// port: ServerProjectile.OnHit — nothing on the base class.
#[crate::probe::hit]
pub fn on_hit() {}

/// port: ServerProjectile.PostDoMove — nothing on the base class.
#[crate::probe::hit]
pub fn post_do_move() {}

/// port: ServerProjectile.IsAValidHit — an invalid entity is a valid hit; not the creator nor the
/// ignored entity (net ids).
#[crate::probe::hit]
pub fn is_a_valid_hit(hit_net_id: Option<u64>, creator_net_id: Option<u64>, ignore_net_id: Option<u64>) -> bool {
    let Some(hit) = hit_net_id else { return true };
    if creator_net_id == Some(hit) {
        return false;
    }
    if ignore_net_id == Some(hit) {
        return false;
    }
    true
}

/// port: ServerProjectile.IsAnIgnoredAI — a `ScientistNPC`.
#[crate::probe::hit]
pub fn is_an_ignored_ai(is_scientist_npc: bool) -> bool {
    is_scientist_npc
}

/// port: ServerProjectile.AutomaticallyRotate
#[crate::probe::hit]
pub fn automatically_rotate() -> bool {
    true
}

/// port: ServerProjectile.GetMaxRange — the ballistic range at 45°, capped by fuse time.
#[crate::probe::hit]
pub fn get_max_range(speed: f32, gravity_modifier: f32, gravity_y: f32, max_fuse_time: f32) -> f32 {
    if gravity_modifier == 0.0 {
        return f32::INFINITY;
    }
    let s = f64::from(mathf::sin(std::f32::consts::PI / 2.0));
    let a = (s * f64::from(speed) * f64::from(speed) / (0.0 - f64::from(gravity_y) * f64::from(gravity_modifier))) as f32;
    let b = (f64::from(speed) * f64::from(max_fuse_time)) as f32;
    mathf::min(a, b)
}
