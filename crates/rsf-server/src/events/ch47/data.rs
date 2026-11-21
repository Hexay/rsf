//! The CH47's data: truth ch47.json (tools/truth Ch47Dump): the world's `CH47DropZone`s and
//! `CH47LandingZone`s (world-dependent: dumped on the world it runs), the prefab's dismount points,
//! each seat prefab's `mountAnchor` chain, the dropped crate's body and the server gibs; plus the prefab's raw fields
//! (truth entities.json, `Params`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};
use serde_json::Value;

use crate::events::data::BodyDef;
use crate::events::heli::data::{bits, chain_of, rot, vec};
use crate::math::unity::transform::Local;

#[derive(Debug, Clone, Copy)]
pub struct LandingZone {
    pub position: PVec3,
    pub rotation: Quat,
    pub dropoff_scale: f32,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct Ch47Data {
    pub drop_zones: Vec<PVec3>,
    pub landing_zones: Vec<LandingZone>,
    pub dismount: Vec<Vec<Local>>,
    /// Seat prefab path → its `mountAnchor` chain under the seat.
    pub seat_anchors: HashMap<String, Vec<Local>>,
    pub crate_body: Option<BodyDef>,
    pub body: super::body::Body,
    /// `serverGibs` and its gib source pieces (local position, rotation), ServerGib.CreateGibs order.
    pub gib_prefab: String,
    pub gibs: Vec<crate::events::heli::wreck::GibPose>,
    pub airfield: super::weights::AirfieldCall,
}

fn body(b: &Value) -> super::body::Body {
    let d = super::body::Body::default();
    let f = |k: &str, x: f32| b.get(k).and_then(bits).unwrap_or(x);
    let v = |k: &str, x: PVec3| b.get(k).and_then(vec).unwrap_or(x);
    super::body::Body {
        mass: f("mass", d.mass),
        drag: f("drag", d.drag),
        angular_drag: f("angularDrag", d.angular_drag),
        center_of_mass: v("centerOfMass", d.center_of_mass),
        inertia: v("inertiaTensor", d.inertia),
        inertia_rotation: b.get("inertiaTensorRotation").and_then(rot).unwrap_or(d.inertia_rotation),
        max_angular_velocity: f("maxAngularVelocity", d.max_angular_velocity),
    }
}

impl Ch47Data {
    pub fn from_json(j: &Value) -> Self {
        let arr = |k: &str| j.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let zone = |z: &Value| {
            Some(LandingZone {
                position: vec(z.get("position")?)?,
                rotation: rot(z.get("rotation")?)?,
                dropoff_scale: z.get("dropoffScale").and_then(bits).unwrap_or(1.0),
            })
        };
        Self {
            drop_zones: arr("dropZones").iter().filter_map(|z| vec(z.get("position")?)).collect(),
            landing_zones: arr("landingZones").iter().filter_map(zone).collect(),
            dismount: arr("dismountPositions").iter().map(chain_of).collect(),
            seat_anchors: j.get("seatAnchors").and_then(Value::as_object).map(|m| m.iter().map(|(k, c)| (k.clone(), chain_of(c))).collect()).unwrap_or_default(),
            crate_body: j.get("crate").and_then(crate::events::data::body_def),
            body: body(j.get("body").unwrap_or(&Value::Null)),
            gib_prefab: j.get("servergibs").and_then(Value::as_str).unwrap_or_default().to_owned(),
            gibs: arr("gibs").iter().filter_map(|g| Some((vec(g.get("position")?)?, rot(g.get("rotation")?)?, crate::events::heli::wreck::gib_name(g)))).collect(),
            airfield: Default::default(),
        }
    }

    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map(|j| Self::from_json(&j)).map_err(|e| e.to_string())
    }
}

/// The controller's serialized fields the port reads (truth entities.json).
#[derive(Debug, Clone)]
pub struct Params {
    pub max_tilt_angle: f32,
    pub ai_altitude_force: f32,
    pub engine_thrust_max: f32,
    pub torque_scale: PVec3,
    pub lift_dot_max: f32,
    pub alt_force_dot_min: f32,
    pub lift_fraction: f32,
    pub thrust_lerp_speed: f32,
    pub scientist: String,
    pub dismountable: String,
    pub locked_crate: String,
}

/// `entities.json`'s fields: floats as JSON numbers, vectors as `{x, y, z}`.
pub fn params(world: &World, e: Entity) -> Params {
    let f = |k: &str, d: f32| crate::events::raw_field(world, e, k).and_then(|v| v.as_f64()).map_or(d, |x| x as f32);
    let s = |k: &str| crate::events::raw_field(world, e, k).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let ts = crate::events::raw_field(world, e, "torqueScale").unwrap_or(Value::Null);
    let c = |k: &str| ts.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    Params {
        max_tilt_angle: f("maxTiltAngle", 0.3),
        ai_altitude_force: f("AiAltitudeForce", 10000.0),
        engine_thrust_max: f("engineThrustMax", 0.0),
        torque_scale: v3(c("x"), c("y"), c("z")),
        lift_dot_max: f("liftDotMax", 0.75),
        alt_force_dot_min: f("altForceDotMin", 0.85),
        lift_fraction: f("liftFraction", 0.25),
        thrust_lerp_speed: f("thrustLerpSpeed", 1.0),
        scientist: s("scientistPrefab"),
        dismountable: s("dismountablePrefab"),
        locked_crate: s("lockedCratePrefab"),
    }
}

/// Startup: `<truth>/ch47.json` (none: no zones; the CH47 still patrols).
pub fn install(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("ch47.json");
    let data = Ch47Data::load(&path).unwrap_or_else(|e| {
        tracing::debug!("ch47: {e}");
        Ch47Data::default()
    });
    world.insert_resource(data);
}
