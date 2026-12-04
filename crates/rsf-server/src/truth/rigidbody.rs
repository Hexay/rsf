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
}

fn bits(c: &Value, k: &str) -> Option<f32> {
    u32::from_str_radix(c.get(k)?.as_str()?, 16).ok().map(f32::from_bits)
}

pub fn parse(c: &Value) -> Option<Body> {
    Some(Body {
        path: c.get("$path")?.as_str()?.to_owned(),
        mass: bits(c, "mass"),
        drag: bits(c, "drag"),
        angular_drag: bits(c, "angularDrag"),
    })
}

impl super::components::Components {
    /// The prefab root's Rigidbody (`GetComponent<Rigidbody>()` on the entity).
    pub fn root_body(&self) -> Option<&Body> {
        self.rigidbodies.iter().find(|b| b.path.is_empty())
    }
}
