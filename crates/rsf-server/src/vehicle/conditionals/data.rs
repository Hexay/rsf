//! Truth vehiclemodules.json (tools/truth `VehicleModuleDump`): per module prefab its
//! `ConditionalObject`s, per car prefab its `moduleSockets`. Floats as f32 bits.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use serde_json::Value;

use crate::math::unity::transform::Local;

/// `ConditionalSocketSettings`.
#[derive(Debug, Clone, Copy)]
pub struct SocketSettings {
    pub on_location: bool,
    /// `LocationCondition`: Middle, Front, Back, NotMiddle, NotFront, NotBack.
    pub location: u8,
    pub on_wheel: bool,
    pub wheel: u8,
}

/// `ConditionalObject`: its restrictions and the module-space centres of the colliders under its
/// GameObject.
#[derive(Debug, Clone)]
pub struct Conditional {
    pub on_health: bool,
    pub health: (f32, f32),
    pub on_adjacent: bool,
    /// `AdjacentCondition`: SameInFront, SameBehind, DifferentInFront, DifferentBehind,
    /// BothDifferent, BothSame.
    pub adjacent: u8,
    /// `AdjacentMatchType`: GroupOrExact, ExactOnly, GroupNotExact.
    pub matching: u8,
    pub on_lockable: bool,
    pub lockable: bool,
    pub sockets: Vec<SocketSettings>,
    pub colliders: Vec<Vec3>,
    pub seat_config: Option<SeatConfig>,
    /// The conditional GameObject's path below the module.
    pub path: Option<String>,
}

/// `CamperSeatConfig` on a conditional's GameObject: each target's local pose chain below the
/// module (HeliDump.ChainOf).
#[derive(Debug, Clone)]
pub struct SeatConfig {
    pub seats: Vec<Option<Vec<Local>>>,
    pub stove: Option<Vec<Local>>,
    pub storage: Option<Vec<Local>>,
}

fn seat_config(s: &Value) -> SeatConfig {
    let chain = |v: &Value| (!v.is_null()).then(|| crate::events::heli::data::chain_of(v));
    SeatConfig {
        seats: s.get("seats").and_then(Value::as_array).into_iter().flatten().map(chain).collect(),
        stove: s.get("stove").and_then(chain),
        storage: s.get("storage").and_then(chain),
    }
}

#[derive(Debug, Clone)]
pub struct ModuleDef {
    /// `VisualGroup`: None, Engine, Cabin, Flatbed.
    pub visual_group: u8,
    pub sockets: usize,
    pub conditionals: Vec<Conditional>,
    pub sliders: Vec<Slider>,
    /// Its ModularCarCentralLockingSwitches' `interactionColliderName`.
    pub switches: Vec<String>,
}

/// `VehicleModuleSlidingComponent`: an armoured window.
#[derive(Debug, Clone)]
pub struct Slider {
    /// `interactionColliderName`
    pub collider: String,
    /// `flag_SliderOpen`
    pub flag: i32,
    pub move_time: f32,
    /// `slidingParts` with a transform.
    pub parts: Vec<SlidingPart>,
}

/// `VehicleModuleSlidingComponent.SlidingPart`: `path` below the module, the two `localPosition`s.
#[derive(Debug, Clone)]
pub struct SlidingPart {
    pub path: String,
    pub open: Vec3,
    pub closed: Vec3,
}

fn slider(s: &Value) -> Option<Slider> {
    let part = |p: &Value| Some(SlidingPart { path: p.get("path")?.as_str()?.to_owned(), open: vec3(p.get("open")?)?, closed: vec3(p.get("closed")?)? });
    Some(Slider {
        collider: s.get("collider")?.as_str()?.to_owned(),
        flag: i32::try_from(s.get("flag")?.as_i64()?).ok()?,
        move_time: s.get("moveTime").and_then(bits).unwrap_or(1.0),
        parts: s.get("parts").and_then(Value::as_array).into_iter().flatten().filter_map(part).collect(),
    })
}

fn switch(b: &Value) -> Option<String> {
    let central_locking = b.get("type")?.as_str()? == "ModularCarCentralLockingSwitch";
    central_locking.then(|| b.get("collider")?.as_str().map(str::to_owned)).flatten()
}

/// `ModularVehicleSocket`: `LocationType` (Middle, Front, Back), `WheelType` (NoWheel,
/// ForwardWheel, BackWheel), car-space position.
#[derive(Debug, Clone, Copy)]
pub struct Socket {
    pub location: u8,
    pub wheel: u8,
    pub position: Vec3,
}

#[derive(Resource, Debug, Default)]
pub struct ModuleData {
    pub modules: HashMap<u32, ModuleDef>,
    pub chassis: HashMap<u32, Vec<Socket>>,
    /// Truth carbodies.json: per car-hierarchy prefab its colliders in attach order (`body_data`).
    pub bodies: HashMap<u32, super::body_data::BodyPrefab>,
    /// Truth vehiclebodies.json: helis', bikes' and horses' colliders and post-ServerInit Rigidbody (`ride_bodies`).
    pub rides: HashMap<u32, super::ride_bodies::RideBody>,
}

fn bits(v: &Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?, 16).ok().map(f32::from_bits)
}

fn vec3(v: &Value) -> Option<Vec3> {
    let a = v.as_array()?;
    Some(rsf_physics::v3(bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?))
}

fn int(v: &Value) -> u8 {
    v.as_u64().unwrap_or(0) as u8
}

fn conditional(c: &Value) -> Option<Conditional> {
    let b = |k: &str| c.get(k).and_then(Value::as_bool).unwrap_or(false);
    let sockets = c.get("socketSettings")?.as_array()?.iter().filter_map(|s| {
        let s = s.as_array()?;
        Some(SocketSettings { on_location: s.first()?.as_bool()?, location: int(s.get(1)?), on_wheel: s.get(2)?.as_bool()?, wheel: int(s.get(3)?) })
    });
    let colliders = c.get("colliders")?.as_array()?.iter().filter(|k| !k.get("isTrigger").and_then(Value::as_bool).unwrap_or(false));
    Some(Conditional {
        on_health: b("restrictOnHealth"),
        health: (bits(c.get("healthMin")?)?, bits(c.get("healthMax")?)?),
        on_adjacent: b("restrictOnAdjacent"),
        adjacent: int(c.get("adjacentRestriction")?),
        matching: int(c.get("adjacentMatch")?),
        on_lockable: b("restrictOnLockable"),
        lockable: b("lockableRestriction"),
        sockets: sockets.collect(),
        // TODO(exact): two dumps differ in the last bits of some centres; the installed one's are used
        colliders: colliders.filter_map(|k| vec3(k.get("center")?)).collect(),
        seat_config: c.get("seatConfig").map(seat_config),
        path: c.get("path").and_then(Value::as_str).map(str::to_owned),
    })
}

impl ModuleData {
    pub fn from_json(j: &Value, id_of: impl Fn(&str) -> Option<u32>) -> Self {
        let mut d = Self::default();
        for (path, m) in j.get("modules").and_then(Value::as_object).into_iter().flatten() {
            let Some(id) = id_of(path) else { continue };
            let list = |k: &str| m.get(k).and_then(Value::as_array).into_iter().flatten();
            d.modules.insert(id, ModuleDef {
                visual_group: m.get("visualGroup").map_or(0, int),
                sockets: m.get("sockets").and_then(Value::as_u64).unwrap_or(1) as usize,
                conditionals: list("conditionals").filter_map(conditional).collect(),
                sliders: list("sliding").filter_map(slider).collect(),
                switches: list("buttons").filter_map(switch).collect(),
            });
        }
        for (path, s) in j.get("chassis").and_then(Value::as_object).into_iter().flatten() {
            let Some(id) = id_of(path) else { continue };
            let socket = |s: &Value| {
                let s = s.as_array()?;
                Some(Socket { location: int(s.first()?), wheel: int(s.get(1)?), position: vec3(s.get(2)?)? })
            };
            d.chassis.insert(id, s.as_array().into_iter().flatten().filter_map(socket).collect());
        }
        d
    }
}

/// Startup: `<truth>/vehiclemodules.json` (`RSF_VEHICLEMODULES_JSON` overrides: a staged dump);
/// none: modules keep no colliders of their own.
pub fn load(world: &mut World) {
    let path = std::env::var_os("RSF_VEHICLEMODULES_JSON")
        .map_or_else(|| world.resource::<crate::config::ServerConfig>().truth.join("vehiclemodules.json"), Into::into);
    let Ok(text) = std::fs::read_to_string(&path) else {
        tracing::debug!("vehicle modules: no {}", path.display());
        return;
    };
    let Some(prefabs) = world.get_resource::<crate::truth::Prefabs>() else { return };
    match serde_json::from_str::<Value>(&text) {
        Ok(j) => {
            let mut d = ModuleData::from_json(&j, |p| prefabs.id_of(p));
            d.bodies = load_bodies(world, &|p| prefabs.id_of(p));
            d.rides = super::ride_bodies::load(world, &|p| prefabs.id_of(p));
            #[cfg(feature = "physx")]
            if world.resource::<crate::config::ServerConfig>().physx {
                super::cooked_hulls::cook_missing(world, d.rides.iter_mut().map(|(id, r)| (*id, &mut r.prefab)));
            }
            world.insert_resource(d);
        }
        Err(e) => tracing::warn!("{}: {e}", path.display()),
    }
}

/// `<truth>/carbodies.json` (`RSF_CARBODIES_JSON` overrides: a staged dump); none: cars keep no live body.
fn load_bodies(world: &World, id_of: &dyn Fn(&str) -> Option<u32>) -> HashMap<u32, super::body_data::BodyPrefab> {
    let path = std::env::var_os("RSF_CARBODIES_JSON")
        .map_or_else(|| world.resource::<crate::config::ServerConfig>().truth.join("carbodies.json"), Into::into);
    let Ok(text) = std::fs::read_to_string(&path) else {
        tracing::debug!("car bodies: no {}", path.display());
        return HashMap::new();
    };
    let mut bodies = match serde_json::from_str::<Value>(&text) {
        Ok(j) => super::body_data::from_json(&j, id_of),
        Err(e) => {
            tracing::warn!("{}: {e}", path.display());
            return HashMap::new();
        }
    };
    // `<truth>/convexhulls.json`: without it a convex collider's car keeps no live body
    let hulls = world.resource::<crate::config::ServerConfig>().truth.join("convexhulls.json");
    match std::fs::read_to_string(&hulls).map_err(|e| e.to_string()).and_then(|t| crate::truth::convex_hulls::ConvexHulls::from_json(&t).map_err(|e| e.to_string())) {
        Ok(h) => super::body_data::attach_hulls(bodies.values_mut(), &h),
        Err(e) => tracing::debug!("convex hulls: {}: {e}", hulls.display()),
    }
    bodies
}
