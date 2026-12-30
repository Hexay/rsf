//! Truth vehiclebodies.json (tools/truth `VehicleBodyDump`): per BaseMountable prefab with a Rigidbody (not ModularCar) its
//! colliders in attach order (carbodies.json's record) and its Rigidbody after ServerInit, read off a spawned
//! instance (research/vehicles/vehicle-bodies.md). Floats as f32 bits.
//! TODO(exact): inertiaTensor(+Rotation) differs in its last bits between two dumps; probably the spawn position's rounding.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};
use serde_json::Value;

use super::body_data::{BodyPrefab, BodyShape, bits, vec3};

/// The Rigidbody's mass frame and solver settings after ServerInit (BaseHelicopter.com,
/// ScrapTransportHelicopter's inertiaTensor, RidableHorse's centreOfMassTransform applied).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RideFrame {
    pub mass: f32,
    pub centre_of_mass: Vec3,
    pub inertia: Vec3,
    pub inertia_rotation: Quat,
    pub drag: f32,
    pub angular_drag: f32,
    pub sleep_threshold: f32,
    pub max_angular_velocity: f32,
    pub pos_iters: u32,
    pub vel_iters: u32,
}

#[derive(Debug, Clone)]
pub struct RideBody {
    pub prefab: BodyPrefab,
    pub frame: RideFrame,
    /// Its child Rigidbodies' paths.
    pub child_bodies: Vec<String>,
    /// Its Joint components; None: a dump without the count.
    pub joints: Option<usize>,
    #[cfg(feature = "physx")]
    pub hinges: Vec<super::child_hinges::ChildHinge>,
}

impl RideBody {
    pub fn has_wheels(&self) -> bool {
        self.prefab.colliders.iter().any(|c| c.shape == BodyShape::Wheel)
    }
}

pub(super) fn frame(live: &Value) -> Option<RideFrame> {
    let q = live.get("inertiaTensorRotation")?.as_array()?;
    let f = |k: &str| live.get(k).and_then(bits);
    let n = |k: &str| live.get(k).and_then(Value::as_u64).map(|x| x as u32);
    Some(RideFrame {
        mass: f("mass")?,
        centre_of_mass: vec3(live.get("centerOfMass")?)?,
        inertia: vec3(live.get("inertiaTensor")?)?,
        inertia_rotation: rsf_physics::quat(bits(q.first()?)?, bits(q.get(1)?)?, bits(q.get(2)?)?, bits(q.get(3)?)?),
        drag: f("drag")?,
        angular_drag: f("angularDrag")?,
        sleep_threshold: f("sleepThreshold")?,
        max_angular_velocity: f("maxAngularVelocity")?,
        pos_iters: n("solverIterations")?,
        vel_iters: n("solverVelocityIterations")?,
    })
}

/// `<truth>/vehiclebodies.json` (`RSF_VEHICLEBODIES_JSON` overrides: a staged dump); a prefab without a live
/// record (a base prefab) or with an unreadable collider is left out. None: those vehicles stay kinematic actors.
pub fn load(world: &World, id_of: &dyn Fn(&str) -> Option<u32>) -> HashMap<u32, RideBody> {
    let path = std::env::var_os("RSF_VEHICLEBODIES_JSON")
        .map_or_else(|| world.resource::<crate::config::ServerConfig>().truth.join("vehiclebodies.json"), Into::into);
    let Ok(text) = std::fs::read_to_string(&path) else {
        tracing::debug!("vehicle bodies: no {}", path.display());
        return HashMap::new();
    };
    let j = match serde_json::from_str::<Value>(&text) {
        Ok(j) => j,
        Err(e) => {
            tracing::warn!("{}: {e}", path.display());
            return HashMap::new();
        }
    };
    let mut prefabs = super::body_data::from_json(&j, id_of);
    let mut out = HashMap::new();
    for (path, rec) in j.as_object().into_iter().flatten() {
        let Some(id) = id_of(path) else { continue };
        let Some(frame) = rec.get("live").and_then(frame) else { continue };
        if let Some(prefab) = prefabs.remove(&id) {
            let child_bodies = rec.pointer("/live/bodies").and_then(Value::as_object).map(|b| b.keys().cloned().collect()).unwrap_or_default();
            let joints = rec.get("joints").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
            #[cfg(feature = "physx")]
            let hinges = super::child_hinges::read(rec);
            out.insert(
                id,
                RideBody {
                    prefab,
                    frame,
                    child_bodies,
                    joints,
                    #[cfg(feature = "physx")]
                    hinges,
                },
            );
        }
    }
    out
}
