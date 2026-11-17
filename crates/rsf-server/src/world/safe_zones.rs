//! `TriggerSafeZone.allSafeZones` of the loaded world: truth's `safezones.<size>.<seed>.json`
//! (tools/truth `SafeZoneDump`), each trigger's `bounds.center`, `GetRadius(localScale)`, its
//! transform, height limits and collider shape. Without the file the world has none; a dump
//! without the shape fields reads as a sphere of the world radius at the bounds centre.
//! Membership (`InSafeZone`): `safe_zone_trigger`.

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
}

#[derive(Resource, Debug, Default)]
pub struct SafeZones(pub Vec<SafeZone>);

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
            Shape::Box(b) => bounds.intersects(&Obb::new(self.position, self.lossy_scale, self.rotation, b)),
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

fn zone(z: &Value) -> Option<SafeZone> {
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
    })
}

fn parse(v: &Value) -> Vec<SafeZone> {
    v.get("safeZones").and_then(Value::as_array).into_iter().flatten().filter_map(zone).collect()
}

/// The zones of world `size`/`seed` from the truth dir in `cfg.truth`.
pub fn load_world(world: &mut World, size: u32, seed: u32) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join(format!("safezones.{size}.{seed}.json"));
    let zones = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map(|v| parse(&v)).unwrap_or_default();
    world.insert_resource(SafeZones(zones));
}

pub fn load(world: &mut World) {
    let Some((size, seed)) = world.get_resource::<super::WorldInfo>().map(|w| (w.size, w.seed)) else { return };
    load_world(world, size, seed);
}

#[cfg(test)]
mod tests {
    use rsf_physics::v3;

    #[test]
    fn parses_bits() {
        let v = serde_json::json!({"safeZones": [{"center": ["3f800000", "40000000", "c0400000"], "radius": "42c80000"}]});
        let z = super::parse(&v);
        assert_eq!(z.len(), 1);
        assert_eq!((z[0].center.x, z[0].center.y, z[0].center.z, z[0].radius), (1.0, 2.0, -3.0, 100.0));
        assert_eq!(z[0].shape, super::Shape::Sphere(100.0));
    }

    #[test]
    fn height_checks() {
        let v = serde_json::json!({"safeZones": [{"center": ["0", "0", "0"], "radius": "42c80000"}]});
        let z = super::parse(&v)[0];
        assert!(z.passes_height_checks(v3(0.0, -19.0, 0.0)));
        assert!(!z.passes_height_checks(v3(0.0, -21.0, 0.0)));
        assert!(z.passes_height_checks(v3(0.0, 500.0, 0.0)));
    }
}
