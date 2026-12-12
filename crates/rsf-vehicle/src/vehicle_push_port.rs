//! `TriggerVehiclePush.FixedUpdate` (TriggerVehiclePush.cs; split from modular_misc_port for size).
//! Breadth pass: unwired. Float expressions evaluate in double and round at the store (Mono).

use rsf_unity::arr::{angle, normalized, scale, sub};
use rsf_unity::mathf::inverse_lerp_exact as inverse_lerp;

use crate::math::{V3, distance_2d};

/// `TriggerVehiclePush`'s inspector values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PushTune {
    pub allow_parent_rigidbody: bool,
    pub use_rigidbody_position: bool,
    pub use_centre_of_mass: bool,
    pub snap_to_axis: bool,
    pub axis_to_snap_to: V3,
    pub min_radius: f32,
    pub max_radius: f32,
    pub max_push_velocity: f32,
}

/// One `entityContents` entry with a usable, non-kinematic body (own or, if allowed, a parent's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PushContent {
    pub body: u64,
    /// `rigidbody.transform.position` or the entity's (per `useRigidbodyPosition`).
    pub body_position: V3,
    pub entity_position: V3,
    /// `bounds.extents`
    pub extents: V3,
    /// `ClosestPoint(trigger position)`
    pub closest_point: V3,
    pub world_center_of_mass: V3,
    pub mass: f32,
}

pub trait PushEnv {
    /// The trigger's contents, minus invalid ones and `thisEntity`; only those with a body that
    /// is not kinematic (`allow_parent`: fall back to `GetComponentInParent<Rigidbody>`).
    /// `None`: no `thisEntity` or no contents set.
    fn push_contents(&mut self, allow_parent: bool) -> Option<Vec<PushContent>>;
    fn position(&mut self) -> V3;
    fn inverse_transform_direction(&mut self, v: V3) -> V3;
    fn transform_direction(&mut self, v: V3) -> V3;
    /// `AddForceAtPosition(force, pos, Force | Impulse)`
    fn add_force_at_position(&mut self, body: u64, force: V3, pos: V3, impulse: bool);
}

fn flat(v: V3) -> V3 {
    [v[0], 0.0, v[2]]
}

/// `Vector3Ex.Direction2D(aimAt, aimFrom)`
fn direction_2d(aim_at: V3, aim_from: V3) -> V3 {
    normalized(sub(flat(aim_at), flat(aim_from)))
}

/// port: TriggerVehiclePush.FixedUpdate
pub fn push_fixed_update(env: &mut dyn PushEnv, t: &PushTune) {
    let Some(contents) = env.push_contents(t.allow_parent_rigidbody) else { return };
    let position = env.position();
    for c in contents {
        let p = if t.use_rigidbody_position { c.body_position } else { c.entity_position };
        let mut num = distance_2d(p, position);
        let num2 = ((c.extents[0] as f64 + c.extents[2] as f64) / 2.0) as f32;
        num = (num as f64 - num2 as f64) as f32;
        let num3 = (1.0 - inverse_lerp(t.min_radius, t.max_radius, num) as f64) as f32;
        let num4 = (1.0 - inverse_lerp((t.min_radius as f64 - 1.0) as f32, t.min_radius, num) as f64) as f32;
        let vector = c.closest_point;
        let mut vector2 = direction_2d(if t.use_centre_of_mass { c.world_center_of_mass } else { vector }, position);
        if t.snap_to_axis {
            let from = env.inverse_transform_direction(vector2);
            let neg = scale(t.axis_to_snap_to, -1.0);
            let closer = angle(from, t.axis_to_snap_to).partial_cmp(&angle(from, neg)) == Some(std::cmp::Ordering::Less);
            vector2 = if !closer {
                scale(env.transform_direction(t.axis_to_snap_to), -1.0)
            } else {
                env.transform_direction(t.axis_to_snap_to)
            };
        }
        let force = scale(scale(scale(vector2, t.max_push_velocity), num3), c.mass);
        env.add_force_at_position(c.body, force, vector, false);
        if num4 > 0.0 {
            let impulse = scale(scale(scale(vector2, 1.0), num4), c.mass);
            env.add_force_at_position(c.body, impulse, vector, true);
        }
    }
}
