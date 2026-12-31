//! vehiclebodies.json's `hinges`: a child Rigidbody hung on its vehicle's root by a HingeJoint (a battering ram's door).

use rsf_physics::library::Trs;
use rsf_physx::hinge::Hinge;
use serde_json::Value;

use super::body_data::{bits, vec3};
use super::ride_bodies::{RideFrame, frame};

#[derive(Debug, Clone)]
pub struct ChildHinge {
    /// The child Rigidbody's GameObject, below the prefab root.
    pub path: String,
    pub levels: Vec<Trs>,
    pub joint: Hinge,
    /// Its Rigidbody.
    pub frame: RideFrame,
    /// Authored so (a ram's door, until the vehicle's first step): the mass frame in `frame` is not computed yet.
    pub kinematic: bool,
}

fn hinge(h: &Value) -> Option<Hinge> {
    let f = |k: &str| h.get(k).and_then(bits);
    let at = |k: &str, i: usize| h.get(k)?.get(i).and_then(bits);
    Some(Hinge {
        anchor: vec3(h.get("anchor")?)?,
        axis: vec3(h.get("axis")?)?,
        bounciness: at("limits", 2)?,
        use_spring: h.get("useSpring")?.as_bool()?,
        mass_scale: f("massScale")?,
        connected_mass_scale: f("connectedMassScale")?,
        min: at("limits", 0)?,
        max: at("limits", 1)?,
        bounce_min_velocity: at("limits", 3)?,
        spring: at("spring", 0)?,
        damper: at("spring", 1)?,
        break_force: f("breakForce")?,
        break_torque: f("breakTorque")?,
    })
}

/// The hinges of prefab record `rec` whose body has a live record.
pub fn read(rec: &Value) -> Vec<ChildHinge> {
    let one = |h: &Value| {
        let path = h.get("path")?.as_str()?.to_owned();
        let levels = crate::events::heli::data::chain_of(h.get("levels")?);
        let body = rec.get("live")?.get("bodies")?.get(&path)?;
        Some(ChildHinge {
            levels: levels.into_iter().map(|l| Trs { position: l.position, rotation: l.rotation, scale: l.scale }).collect(),
            joint: hinge(h)?,
            frame: frame(body)?,
            kinematic: body.get("isKinematic")?.as_bool()?,
            path,
        })
    };
    rec.get("hinges").and_then(Value::as_array).into_iter().flatten().filter_map(one).collect()
}
