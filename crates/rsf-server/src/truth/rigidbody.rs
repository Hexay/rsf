//! components.json's `Rigidbody` records (truthdata7 on): node path and the dumped f32 bits of
//! the fields code reads. A dump before truthdata7 has only `$path` (the fields read `None`).

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// Node path below the prefab root (`""` = the root).
    pub path: String,
    pub mass: Option<f32>,
    pub drag: Option<f32>,
    pub angular_drag: Option<f32>,
    pub sleep_threshold: Option<f32>,
    pub max_angular_velocity: Option<f32>,
    /// `solverIterations`, `solverVelocityIterations`.
    pub solver_iterations: Option<(u32, u32)>,
    /// `collisionDetectionMode` by name ("Discrete", "ContinuousSpeculative", …).
    pub collision: Option<String>,
    /// `RigidbodyConstraints` bits.
    pub constraints: Option<u32>,
    pub kinematic: bool,
    /// `centerOfMass`, `inertiaTensor` when neither is automatic. TODO(exact): `inertiaTensorRotation` isn't dumped.
    pub mass_frame: Option<([f32; 3], [f32; 3])>,
}

impl Body {
    /// `CollisionDetectionMode`'s value.
    pub fn collision_mode(&self) -> Option<u32> {
        match self.collision.as_deref()? {
            "Discrete" => Some(0),
            "Continuous" => Some(1),
            "ContinuousDynamic" => Some(2),
            "ContinuousSpeculative" => Some(3),
            _ => None,
        }
    }
}

fn bits(c: &Value, k: &str) -> Option<f32> {
    u32::from_str_radix(c.get(k)?.as_str()?, 16).ok().map(f32::from_bits)
}

fn bits3(c: &Value, k: &str) -> Option<[f32; 3]> {
    let at = |i: usize| u32::from_str_radix(c.get(k)?.get(i)?.as_str()?, 16).ok().map(f32::from_bits);
    Some([at(0)?, at(1)?, at(2)?])
}

pub fn parse(c: &Value) -> Option<Body> {
    let int = |k: &str| c.get(k).and_then(Value::as_u64).map(|v| v as u32);
    let set = |automatic: &str| c.get(automatic).and_then(Value::as_bool) == Some(false);
    Some(Body {
        path: c.get("$path")?.as_str()?.to_owned(),
        mass: bits(c, "mass"),
        drag: bits(c, "drag"),
        angular_drag: bits(c, "angularDrag"),
        sleep_threshold: bits(c, "sleepThreshold"),
        max_angular_velocity: bits(c, "maxAngularVelocity"),
        solver_iterations: int("solverIterations").zip(int("solverVelocityIterations")),
        collision: c.get("collisionDetectionMode").and_then(Value::as_str).map(str::to_owned),
        constraints: int("constraints"),
        kinematic: c.get("isKinematic").and_then(Value::as_bool).unwrap_or(false),
        mass_frame: if set("automaticCenterOfMass") && set("automaticInertiaTensor") { bits3(c, "centerOfMass").zip(bits3(c, "inertiaTensor")) } else { None },
    })
}

impl super::components::Components {
    /// The prefab root's Rigidbody (`GetComponent<Rigidbody>()` on the entity).
    pub fn root_body(&self) -> Option<&Body> {
        self.rigidbodies.iter().find(|b| b.path.is_empty())
    }
}
