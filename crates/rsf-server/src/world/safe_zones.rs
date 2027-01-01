//! `TriggerSafeZone.allSafeZones` of the loaded world: truth's `safezones.<size>.<seed>.json`
//! (tools/truth `SafeZoneDump`), each trigger's `bounds.center`, `GetRadius(localScale)`, its
//! transform, height limits and collider shape. Without the file the world has none; a dump
//! without the shape fields reads as a sphere of the world radius at the bounds centre.
//! Membership (`InSafeZone`): `safe_zone_trigger`.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// `SphereCollider.radius` (unscaled: `CheckIntersects` reads it raw).
    Sphere(f32),
    Box(Bounds),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafeZone {
    pub center: Vec3,
    pub radius: f32,
    pub position: Vec3,
    pub rotation: Quat,
    pub lossy_scale: Vec3,
    pub max_depth: f32,
    pub max_altitude: f32,
    pub shape: Shape,
    /// Its monument record's `interestLayers` (monumenttriggers.json, by the dump's `$path`).
    pub interest_layers: i32,
}

/// And the zones each NPC player is in (a player's are its own).
#[derive(Resource, Debug, Default)]
pub struct SafeZones(pub Vec<SafeZone>, pub BTreeMap<Entity, super::safe_zone_trigger::Contacts>);

impl SafeZone {
    /// port: TriggerSafeZone.PassesHeightChecks
    #[crate::probe::hit]
    pub fn passes_height_checks(&self, p: Vec3) -> bool {
        let y = self.position.y;
        let d = (y - p.y).abs();
        !(self.max_depth != -1.0 && p.y < y && d > self.max_depth) && !(self.max_altitude != -1.0 && p.y > y && d > self.max_altitude)
    }

    /// port: TriggerSafeZone.CheckIntersects
    #[crate::probe::hit]
    pub fn intersects(&self, bounds: &Obb) -> bool {
        match self.shape {
            Shape::Sphere(r) => crate::entity::tick_history::magnitude(bounds.closest_point(self.position) - self.position) < r,
            Shape::Box(b) => bounds.intersects(&self.obb(b)),
        }
    }

    fn obb(&self, b: Bounds) -> Obb {
        Obb::new(self.position, self.lossy_scale, self.rotation, b)
    }

    /// `triggerCollider.bounds`.
    pub fn collider_bounds(&self) -> Bounds {
        match self.shape {
            Shape::Sphere(_) => Bounds { center: self.center, extents: v3(self.radius, self.radius, self.radius) },
            Shape::Box(b) => crate::stability::queue::to_bounds(&self.obb(b)),
        }
    }

    /// Whether an `OverlapSphere` at `p` finds the trigger.
    pub fn touches(&self, p: Vec3, radius: f32) -> bool {
        match self.shape {
            Shape::Sphere(_) => crate::entity::tick_history::magnitude(p - self.center) <= self.radius + radius,
            Shape::Box(b) => self.obb(b).distance(p) <= radius,
        }
    }
}

/// port: TriggerSafeZone.IsBoundsInsideSafeZone (no `TriggerSafeZoneOverride` combat zones exist
/// on our worlds; the game mode keeps safe zones on).
#[crate::probe::hit]
pub fn is_bounds_inside(world: &World, bounds: &Obb) -> bool {
    world.get_resource::<SafeZones>().is_some_and(|z| z.0.iter().any(|z| z.intersects(bounds)))
}

fn bits(v: &Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?, 16).ok().map(f32::from_bits)
}

fn vec(v: Option<&Value>) -> Option<Vec3> {
    let c = v?.as_array()?;
    Some(v3(bits(c.first()?)?, bits(c.get(1)?)?, bits(c.get(2)?)?))
}

fn zone(z: &Value, interest_layers: i32) -> Option<SafeZone> {
    let center = vec(z.get("center"))?;
    let radius = bits(z.get("radius")?)?;
    let f = |k: &str, d: f32| z.get(k).and_then(bits).unwrap_or(d);
    let rotation = z.get("rotation").and_then(Value::as_array).and_then(|q| Some(quat(bits(&q[0])?, bits(q.get(1)?)?, bits(q.get(2)?)?, bits(q.get(3)?)?)));
    let shape = match (vec(z.get("boxCenter")), vec(z.get("boxSize"))) {
        (Some(c), Some(s)) => Shape::Box(Bounds::from_size(c, s)),
        _ => Shape::Sphere(f("sphereRadius", radius)),
    };
    Some(SafeZone {
        center,
        radius,
        position: vec(z.get("position")).unwrap_or(center),
        rotation: rotation.unwrap_or(quat(0.0, 0.0, 0.0, 1.0)),
        lossy_scale: vec(z.get("lossyScale")).unwrap_or(v3(1.0, 1.0, 1.0)),
        max_depth: f("maxDepth", 20.0),
        max_altitude: f("maxAltitude", -1.0),
        shape,
        interest_layers,
    })
}

/// Fails on a zone whose `$path` names no record in `monuments`.
pub fn parse(v: &Value, monuments: &crate::truth::triggers::MonumentTriggers) -> Result<Vec<SafeZone>, String> {
    let mut out = Vec::new();
    for z in v.get("safeZones").and_then(Value::as_array).into_iter().flatten() {
        let path = z.get("$path").and_then(Value::as_str).unwrap_or_default();
        let own = z.get("interestLayers").and_then(Value::as_i64).and_then(|l| i32::try_from(l).ok());
        let listed = || monuments.record_at(path).map(|r| r.interest_layers);
        let layers = own.or_else(listed).ok_or_else(|| format!("safezones: no monumenttriggers.json record for `{path}`"))?;
        out.extend(zone(z, layers));
    }
    Ok(out)
}

/// The zones of world `size`/`seed` from the truth dir in `cfg.truth`.
pub fn load_world(world: &mut World, size: u32, seed: u32) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join(format!("safezones.{size}.{seed}.json"));
    install(world, std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()));
}

/// The loaded world's (`world::scene_files`).
pub fn load(world: &mut World) {
    if world.contains_resource::<super::WorldInfo>() {
        let v = super::scene_files::read(world, "safezones");
        install(world, v);
    }
}

fn install(world: &mut World, v: Option<Value>) {
    let zones = v.map(|v| parse(&v, &world.resource::<crate::truth::Prefabs>().monument_triggers).unwrap_or_else(|e| panic!("{e}")));
    world.insert_resource(SafeZones(zones.unwrap_or_default(), BTreeMap::new()));
}
