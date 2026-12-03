//! Truth carbodies.json (tools/truth `CarBodyDump`): per car-hierarchy entity prefab its colliders in
//! `GetComponentsInChildren<Collider>(true)` order, the order Unity attaches a hierarchy's shapes to a car's
//! Rigidbody (research/vehicles/car-sim.md § d2). Floats as f32 bits.

use std::collections::HashMap;

use rsf_physics::library::Trs;
use rsf_physics::Vec3;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum BodyShape {
    Box { center: Vec3, size: Vec3 },
    Sphere { center: Vec3, radius: f32 },
    /// `direction` 0/1/2 = X/Y/Z.
    Capsule { center: Vec3, radius: f32, height: f32, direction: u8 },
    /// `mesh`: `sharedMesh.name`; `hull`: its cooked hull's PxShapes.Record words from word 17 (truth convexhulls.json,
    /// [`attach_hulls`]), `None` before or without one.
    Mesh { convex: bool, mesh: Option<String>, hull: Option<Vec<u32>> },
    /// A WheelCollider: no shape on the actor (CarShapesTap, research/vehicles/car-sim.md § Push 3), but it counts in a
    /// conditional's collider order.
    Wheel,
}

impl BodyShape {
    /// tools/tap PxShapes.Owners' collider kind: 1 box, 2 sphere, 3 capsule, 4 mesh, 0 other.
    pub fn kind(&self) -> u32 {
        match self {
            BodyShape::Box { .. } => 1,
            BodyShape::Sphere { .. } => 2,
            BodyShape::Capsule { .. } => 3,
            BodyShape::Mesh { .. } => 4,
            BodyShape::Wheel => 0,
        }
    }

    pub fn center(&self) -> Vec3 {
        match self {
            BodyShape::Box { center, .. } | BodyShape::Sphere { center, .. } | BodyShape::Capsule { center, .. } => *center,
            BodyShape::Mesh { .. } | BodyShape::Wheel => Vec3::ZERO,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BodyCollider {
    pub path: String,
    /// `Collider.enabled` in the prefab.
    pub enabled: bool,
    /// Every GameObject from the collider's up to (not including) the prefab root active in the prefab.
    pub active: bool,
    pub trigger: bool,
    pub layer: u8,
    /// Local poses below the prefab root down to the collider's GameObject.
    pub levels: Vec<Trs>,
    pub shape: BodyShape,
}

impl BodyCollider {
    /// A shape of the Rigidbody once the hierarchy sits under it.
    pub fn attached(&self) -> bool {
        self.enabled && self.active && self.shape != BodyShape::Wheel
    }
}

fn bits(v: &Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?, 16).ok().map(f32::from_bits)
}

fn vec3(v: &Value) -> Option<Vec3> {
    let a = v.as_array()?;
    Some(rsf_physics::v3(bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?))
}

fn collider(c: &Value) -> Option<BodyCollider> {
    let f = |k: &str| c.get(k).and_then(bits);
    let shape = match c.get("type")?.as_str()? {
        "BoxCollider" => BodyShape::Box { center: vec3(c.get("center")?)?, size: vec3(c.get("size")?)? },
        "SphereCollider" => BodyShape::Sphere { center: vec3(c.get("center")?)?, radius: f("radius")? },
        "CapsuleCollider" => BodyShape::Capsule {
            center: vec3(c.get("center")?)?,
            radius: f("radius")?,
            height: f("height")?,
            direction: c.get("direction")?.as_u64()? as u8,
        },
        "MeshCollider" => BodyShape::Mesh {
            convex: c.get("convex").and_then(Value::as_bool).unwrap_or(false),
            mesh: c.get("mesh").and_then(Value::as_str).map(str::to_owned),
            hull: None,
        },
        "WheelCollider" => BodyShape::Wheel,
        _ => return None,
    };
    let levels = crate::events::heli::data::chain_of(c.get("levels")?)
        .into_iter()
        .map(|l| Trs { position: l.position, rotation: l.rotation, scale: l.scale })
        .collect();
    let b = |k: &str| c.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(BodyCollider {
        path: c.get("path")?.as_str()?.to_owned(),
        enabled: b("enabled"),
        active: b("active"),
        trigger: b("isTrigger"),
        layer: c.get("layer").and_then(Value::as_u64).unwrap_or(0) as u8,
        levels,
        shape,
    })
}

/// A car-hierarchy prefab's body inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyPrefab {
    pub colliders: Vec<BodyCollider>,
    /// A chassis' prefab `Rigidbody.mass` (its `Mass`).
    pub rigidbody_mass: Option<f32>,
    /// A module's `mass` field.
    pub mass: Option<f32>,
    /// `centreOfMassTransform.localPosition`.
    pub centre_of_mass: Option<Vec3>,
}

/// Per prefab id; a prefab with an unreadable collider is left out (its body can't be built).
pub fn from_json(j: &Value, id_of: impl Fn(&str) -> Option<u32>) -> HashMap<u32, BodyPrefab> {
    let mut out = HashMap::new();
    for (path, rec) in j.as_object().into_iter().flatten() {
        let Some(id) = id_of(path) else { continue };
        let list = rec.get("colliders").and_then(Value::as_array).into_iter().flatten();
        let Some(colliders) = list.map(collider).collect::<Option<Vec<_>>>() else { continue };
        out.insert(id, BodyPrefab {
            colliders,
            rigidbody_mass: rec.get("rigidbodyMass").and_then(bits),
            mass: rec.get("mass").and_then(bits),
            centre_of_mass: rec.get("centreOfMass").and_then(vec3),
        });
    }
    out
}

/// Each convex MeshCollider's cooked hull by its mesh name.
pub fn attach_hulls<'a>(bodies: impl IntoIterator<Item = &'a mut BodyPrefab>, hulls: &crate::truth::convex_hulls::ConvexHulls) {
    for b in bodies {
        for c in &mut b.colliders {
            if let BodyShape::Mesh { convex: true, mesh: Some(m), hull } = &mut c.shape {
                *hull = hulls.get(m).map(|h| h.record_tail());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    fn read(name: &str) -> Value {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(crate::config::DEFAULT_TRUTH);
        serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
    }

    /// carbodies.json `rigidbodyMass` is components.json's root Rigidbody `mass` (docs/truth/TRUTH-EXTRACTOR.md).
    #[test]
    #[ignore = "needs out/truth/26139947 carbodies.json + components.json"]
    fn chassis_mass_matches_root_rigidbody() {
        let (bodies, comps) = (read("carbodies.json"), read("components.json"));
        let root_mass = |path: &str| {
            let p = comps["prefabs"].as_array()?.iter().find(|p| p["path"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(path)))?;
            let rb = p["components"].as_array()?.iter().find(|c| c["$type"] == "Rigidbody" && c["$path"] == "")?;
            rb["mass"].as_str().map(str::to_owned)
        };
        let mut checked = 0;
        for (path, rec) in bodies.as_object().unwrap() {
            let Some(mass) = rec["rigidbodyMass"].as_str() else { continue };
            assert_eq!(root_mass(path).as_deref(), Some(mass), "{path}");
            checked += 1;
        }
        assert!(checked > 0);
    }
}
