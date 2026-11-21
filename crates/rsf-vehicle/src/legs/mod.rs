//! FIMSpace `LegsAnimator` (+ `FIMSpace.FTools` IK) as RidableHorse's `serverLegsAnimator` runs it
//! (RidableHorse.cs:259, on `Horse_RootBone`): leg IK, hips height/stability and the bone writes
//! the ragdoll seed, the horse colliders and the spine_3 mount points read. Breadth pass, unwired.
//! Configuration: data/legs/ridablehorse.json (truth `LegsDump.cs`, docs/truth/TRUTH-EXTRACTOR.md).
//!
//! The bone tree is [`skeleton::Skeleton`] (rsf-unity's Transform math); ground rays, the body
//! velocity and the Unity built-ins rsf-unity lacks are [`LegsEnv`] leaves.

// Vanilla's `!(a > b)` guards take NaN; they stay negated comparisons.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod animator;
pub mod animator_blends;
pub mod animator_control;
pub mod animator_init;
pub mod config;
pub mod config_parse;
pub mod hips;
pub mod hips_adjust;
pub mod hips_impulse;
pub mod hips_stack;
pub mod hubs;
pub mod ik_bone;
pub mod ik_hint;
pub mod ik_limb;
pub mod leg;
pub mod leg_align;
pub mod leg_elevate;
pub mod leg_glue;
pub mod leg_ik;
pub mod leg_life;
pub mod leg_raycast;
pub mod motion;
pub mod muscle;
pub mod skeleton;
#[cfg(test)]
mod tests;

pub use rsf_physics::{Quat, Vec3, quat, v3};

/// `RaycastHit` as the legs read it; `collider` is `hit.transform` (`None`: a synthesized hit).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hit {
    pub point: Vec3,
    pub normal: Vec3,
    pub collider: Option<u64>,
}

/// `QueryTriggerInteraction`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TriggerInteraction {
    UseGlobal,
    #[default]
    Ignore,
    Collide,
}

/// What the legs ask the engine. Each `u_*` is a Unity built-in rsf-unity has no port of yet.
// TODO(exact): implement every `u_*` from rsf_server::math::unity (bit-exact) in the exact pass.
pub trait LegsEnv {
    /// `Time.deltaTime`
    fn delta_time(&self) -> f32;
    /// `Time.time`
    fn time(&self) -> f32;
    /// `Time.unscaledTime`
    fn unscaled_time(&self) -> f32;
    /// `Physics.Linecast(from, to, out hit, mask, trigger)`
    fn linecast(&mut self, from: Vec3, to: Vec3, mask: i32, trigger: TriggerInteraction) -> Option<Hit>;
    /// `Physics.SphereCast(origin, radius, dir, out hit, distance, mask, trigger)`
    fn sphere_cast(&mut self, origin: Vec3, radius: f32, dir: Vec3, distance: f32, mask: i32, trigger: TriggerInteraction) -> Option<Hit>;
    /// The horse's `Rigidbody.linearVelocity` (`None`: no Rigidbody found by `IEStart`).
    fn body_velocity(&mut self) -> Option<Vec3>;
    /// `Mathf.LerpUnclamped`
    fn u_lerp_unclamped(&self, a: f32, b: f32, t: f32) -> f32;
    /// `Mathf.SmoothDamp(current, target, ref velocity, smoothTime, maxSpeed, deltaTime)`
    fn u_smooth_damp(&self, current: f32, target: f32, velocity: &mut f32, smooth_time: f32, max_speed: f32, dt: f32) -> f32;
    /// `Vector3.SmoothDamp(current, target, ref velocity, smoothTime, maxSpeed, deltaTime)`
    fn u_smooth_damp_v(&self, current: Vec3, target: Vec3, velocity: &mut Vec3, smooth_time: f32, max_speed: f32, dt: f32) -> Vec3;
    /// `Vector3.Lerp`
    fn u_lerp_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3;
    /// `Vector3.LerpUnclamped`
    fn u_lerp_unclamped_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3;
    /// `Vector3.Slerp`
    fn u_slerp_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3;
    /// `Vector3.SlerpUnclamped`
    fn u_slerp_unclamped_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3;
    /// `Vector3.ProjectOnPlane`
    fn u_project_on_plane(&self, v: Vec3, normal: Vec3) -> Vec3;
    /// `Quaternion.LerpUnclamped`
    fn u_lerp_unclamped_q(&self, a: Quat, b: Quat, t: f32) -> Quat;
    /// `Quaternion.SlerpUnclamped`
    fn u_slerp_unclamped_q(&self, a: Quat, b: Quat, t: f32) -> Quat;
    /// `AnimationCurve.Evaluate` of a vanilla curve this crate keeps keys for (rsf_farm::curve has
    /// the plain-curve port; the curve object's segment cache is per vanilla instance).
    fn u_curve(&self, keys: &[[f32; 4]], t: f32) -> f32 {
        rsf_farm::curve::evaluate(keys, t)
    }
}

/// `Vector3 / float`
pub fn div(v: Vec3, d: f32) -> Vec3 {
    v3(v.x / d, v.y / d, v.z / d)
}

/// `Vector3.Scale`
pub fn scale_v(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// `Vector3.Distance` (the managed `(a - b).magnitude`).
pub fn distance(a: Vec3, b: Vec3) -> f32 {
    rsf_unity::unity::magnitude(a - b)
}

/// port: FIMSpace.FEngineering.QToLocal(Quaternion,Quaternion)
pub fn q_to_local(parent: Quat, world: Quat) -> Quat {
    rsf_unity::unity::mul(rsf_unity::unity::inverse(parent), world)
}

/// `FEngineering.QToWorld(parentRotation, localRotation)`
pub fn q_to_world(parent: Quat, local: Quat) -> Quat {
    rsf_unity::unity::mul(parent, local)
}
