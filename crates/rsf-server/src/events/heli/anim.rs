//! `AIHelicopterAnimation`: the rotor pivot's tilt (forward/back and strafe from the frame's move
//! direction, plus a sway on a smoothed clock). The door guns hang under the pivot, so it places
//! their muzzles; `Save` sends it as `tiltRot`.

use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::PatrolHeli;
use crate::math::mathf::{clamp01, lerp_exact};
use crate::math::unity;

/// The component's serialized fields.
#[derive(Debug, Clone, Copy)]
pub struct AnimParams {
    pub degree_max: f32,
    pub impact_sway_amount: f32,
    pub sway_amount: f32,
    pub sway_smoothing_factor: f32,
}

/// Its runtime fields.
#[derive(Debug, Clone, Copy, Default)]
pub struct Anim {
    pub last_position: PVec3,
    pub forward_back: f32,
    pub strafe: f32,
    pub smoothed_time: f32,
    /// `rotorPivot.localRotation`
    pub rotor_pivot: Quat,
    /// A restored pivot and the Euler angles it came from: `eulerAngles` of it is that, not the
    /// round trip (ulps off), until the pivot moves.
    pub restored_tilt: Option<(Quat, PVec3)>,
}

impl Anim {
    /// `rotorPivot.localRotation.eulerAngles`
    pub fn tilt_euler(&self) -> PVec3 {
        match self.restored_tilt {
            Some((q, e)) if q == self.rotor_pivot => e,
            _ => unity::euler_angles(self.rotor_pivot),
        }
    }
}

fn tilt(p: &AnimParams, dir: PVec3, axis: PVec3, last: f32, dt: f32) -> f32 {
    let num = unity::angle_v(dir, axis);
    let num2 = unity::angle_v(dir, -axis);
    let num3 = 1.0 - clamp01(num / p.degree_max);
    let num4 = 1.0 - clamp01(num2 / p.degree_max);
    lerp_exact(last, num3 - num4, dt * 2.0)
}

/// port: AIHelicopterAnimation.GetCurrentMoveDirection
#[crate::probe::hit]
fn move_direction(h: &PatrolHeli) -> PVec3 {
    unity::normalized_v(h.pos - h.anim.last_position)
}

/// port: AIHelicopterAnimation.UpdateForwardBackTilting
#[crate::probe::hit(vector = super::vector::update_forward_back_tilting)]
pub(super) fn update_forward_back_tilting(p: &AnimParams, h: &mut PatrolHeli, dt: f32) {
    h.anim.forward_back = tilt(p, move_direction(h), unity::rotate(h.rot, unity::FORWARD), h.anim.forward_back, dt);
}

/// port: AIHelicopterAnimation.UpdateStrafeTilting
#[crate::probe::hit(vector = super::vector::update_strafe_tilting)]
pub(super) fn update_strafe_tilting(p: &AnimParams, h: &mut PatrolHeli, dt: f32) {
    h.anim.strafe = tilt(p, move_direction(h), unity::rotate(h.rot, v3(1.0, 0.0, 0.0)), h.anim.strafe, dt);
}

/// port: AIHelicopterAnimation.ModifyHelicopterAngles
#[crate::probe::hit(vector = super::vector::modify_helicopter_angles)]
pub(super) fn modify_helicopter_angles(p: &AnimParams, a: &mut Anim) {
    let (s, c) = (f64::from(a.smoothed_time).sin() as f32, f64::from(a.smoothed_time).cos() as f32);
    let sway = f64::from(p.sway_amount);
    let x = (f64::from(a.forward_back * p.impact_sway_amount) + f64::from(s) * sway) as f32;
    let z = (f64::from(0.0 - a.strafe * p.impact_sway_amount) - f64::from(c) * sway / 2.0) as f32;
    a.rotor_pivot = unity::transform::store(unity::euler(v3(x, 0.0, z)));
}

/// port: AIHelicopterAnimation.UpdateLastPosition
#[crate::probe::hit]
pub fn update_last_position(h: &mut PatrolHeli) {
    h.anim.last_position = h.pos;
}

/// port: AIHelicopterAnimation.UpdateAnimation
#[crate::probe::hit(vector = super::vector::update_animation)]
pub fn update(p: &AnimParams, h: &mut PatrolHeli, time: f32, dt: f32) {
    update_forward_back_tilting(p, h, dt);
    update_strafe_tilting(p, h, dt);
    modify_helicopter_angles(p, &mut h.anim);
    h.anim.smoothed_time = lerp_exact(h.anim.smoothed_time, time, p.sway_smoothing_factor * dt);
}

/// A transform's pose chain under the heli (`links` from the rotor pivot down), the pivot as
/// animated.
pub fn rotor_chain(h: &PatrolHeli, links: &[unity::transform::Local]) -> Vec<unity::transform::Local> {
    let mut chain = vec![unity::transform::Local { position: h.pos, rotation: h.rot, scale: PVec3::ONE }];
    chain.extend(links.iter().copied());
    if let Some(pivot) = chain.get_mut(1) {
        pivot.rotation = h.anim.rotor_pivot;
    }
    chain
}
