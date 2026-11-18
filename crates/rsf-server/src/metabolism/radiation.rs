//! The monuments' `TriggerRadiation` volumes placed in this world (truth radiation.json ×
//! the map's prefab records) and `BaseEntity.radiationLevel` over them. A trigger's contents
//! are not tracked: outside its collider the dose formula is 0 already.

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::euler;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use crate::entity::Transform;
use crate::math::mathf::{clamp01, inverse_lerp};
use crate::physics::Physics;
use crate::truth::StringPool;
use crate::truth::radiation::{RadiationVolume, Shape};
use crate::world::WorldInfo;

/// `Radiation.MaxExposureProtection`; `Rust.DamageType.RadiationExposure`.
const MAX_EXPOSURE_PROTECTION: f32 = 0.5;
const RADIATION_EXPOSURE: usize = 17;
/// `UseLOSCheck`'s layers (`Construction`).
const LOS_MASK: i32 = 2_097_152;

/// One trigger in world space.
#[derive(Debug, Clone)]
pub struct Zone {
    pub v: RadiationVolume,
    pub position: PVec3,
    pub rotation: Quat,
    pub lossy_scale: PVec3,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct RadiationZones(pub Vec<Zone>);

/// Zones that come and go with their owner (a puzzle reset's pre-reset spheres).
#[derive(Resource, Debug, Clone, Default)]
pub struct OwnedZones(pub std::collections::BTreeMap<Entity, Vec<Zone>>);

/// Created (non-entity) prefabs' triggers, `(GameObject path, volume)` in prefab space (truth
/// radiation.json `prefabs`).
#[derive(Resource, Debug, Clone, Default)]
pub struct PrefabTriggers(pub std::collections::BTreeMap<String, Vec<(String, RadiationVolume)>>);

/// Entity-carried triggers active in the dumped scene, by their root's world position (truth
/// radiation.json `scene`).
#[derive(Resource, Debug, Clone, Default)]
pub struct EntityTriggers(pub Vec<([f32; 3], RadiationVolume)>);

fn vec(a: [f32; 3]) -> PVec3 {
    v3(a[0], a[1], a[2])
}

fn scale(a: PVec3, b: PVec3) -> PVec3 {
    v3(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// Reads `<rsf.truth>/radiation.json` (optional: without it no monument irradiates) and
/// [`install`]s its volumes.
pub fn load(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("radiation.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return tracing::warn!("radiation: {} missing — no radiation zones", path.display());
    };
    match serde_json::from_str(&text) {
        Ok(v) => {
            install(world, &crate::truth::radiation::parse(&v));
            world.insert_resource(PrefabTriggers(crate::truth::radiation::parse_prefabs(&v)));
            world.insert_resource(EntityTriggers(crate::truth::radiation::parse_entity_triggers(&v)));
        }
        Err(e) => tracing::warn!("radiation: {}: {e}", path.display()),
    }
}

/// Every map prefab record with triggers in `volumes` (by `StringPool` id) gets them at
/// `position + Euler(rotation) · (scale ⊙ local)`.
pub fn install(world: &mut World, volumes: &std::collections::BTreeMap<String, Vec<RadiationVolume>>) {
    let pool = world.resource::<StringPool>();
    let by_id: std::collections::HashMap<u32, &Vec<RadiationVolume>> =
        volumes.iter().map(|(k, v)| (pool.get(k), v)).collect();
    let mut zones = Vec::new();
    for p in &world.resource::<WorldInfo>().prefabs {
        let Some(list) = by_id.get(&p.id) else { continue };
        let (pos, s) = (v3(p.position.x, p.position.y, p.position.z), v3(p.scale.x, p.scale.y, p.scale.z));
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        for v in list.iter() {
            let [x, y, z, w] = v.rotation;
            zones.push(Zone {
                position: pos + rot.rotate(scale(s, vec(v.position))),
                rotation: rot.mul_native(Quat { x, y, z, w }),
                lossy_scale: scale(s, vec(v.lossy_scale)),
                v: v.clone(),
            });
        }
    }
    tracing::info!("radiation: {} monument trigger(s) placed", zones.len());
    world.insert_resource(RadiationZones(zones));
}

fn distance(a: PVec3, b: PVec3) -> f32 {
    crate::entity::tick_history::magnitude(a - b)
}

/// `position`'s per-axis distance from the box's centre in its frame, and its half extents.
fn box_axes(z: &Zone, center: [f32; 3], size: [f32; 3], position: PVec3) -> ([f32; 3], [f32; 3]) {
    let c = z.position + z.rotation.rotate(scale(z.lossy_scale, vec(center)));
    let ext = scale(vec(size) * 0.5, z.lossy_scale);
    let d = z.rotation.rotate_inv(position - c);
    ([d.x.abs(), d.y.abs(), d.z.abs()], [ext.x, ext.y, ext.z])
}

/// Whether `position` is inside the zone's collider.
fn holds(z: &Zone, position: PVec3) -> bool {
    match z.v.shape {
        Shape::Sphere(r) => distance(z.position, position) <= r,
        Shape::Box { center, size } => {
            let (d, e) = box_axes(z, center, size, position);
            (0..3).all(|i| d[i] <= e[i])
        }
    }
}

/// Each player's and player-type NPC's monument zones (indices into [`RadiationZones`]) by
/// position, and the zones' positions: the triggers' contents for the plugin hooks.
pub fn contents(world: &mut World) -> (Vec<(Entity, usize)>, Vec<[f32; 3]>) {
    let mut zones = world.get_resource::<RadiationZones>().map(|z| z.0.clone()).unwrap_or_default();
    zones.extend(entity_zones(world));
    let mut q = world.query_filtered::<(Entity, &Transform), Or<(With<crate::entity::player::Player>, With<crate::npc::Npc>)>>();
    let mut found = Vec::new();
    for (e, tf) in q.iter(world) {
        let pos: PVec3 = tf.position.into();
        found.extend(zones.iter().enumerate().filter(|(_, z)| holds(z, pos)).map(|(i, _)| (e, i)));
    }
    (found, zones.iter().map(|z| [z.position.x, z.position.y, z.position.z]).collect())
}

/// The [`EntityTriggers`] of `RadiationSphere` entities standing at a dumped root (zero-dose
/// triggers: plugin hooks only), in entity order.
fn entity_zones(world: &mut World) -> Vec<Zone> {
    let Some(triggers) = world.get_resource::<EntityTriggers>().map(|t| t.0.clone()) else { return Vec::new() };
    let mut q = world.query_filtered::<(Entity, &Transform), With<crate::radiation_sphere::RadiationSphere>>();
    let mut ents: Vec<(Entity, Transform)> = q.iter(world).map(|(e, tf)| (e, *tf)).collect();
    ents.sort_by_key(|(e, _)| *e);
    let mut zones = Vec::new();
    for (_, tf) in ents {
        let pos: PVec3 = tf.position.into();
        let rot = euler(tf.rotation.x, tf.rotation.y, tf.rotation.z);
        for (_, v) in triggers.iter().filter(|(root, _)| distance(vec(*root), pos) < 1.0) {
            let [x, y, z, w] = v.rotation;
            zones.push(Zone {
                position: pos + rot.rotate(vec(v.position)),
                rotation: rot.mul_native(Quat { x, y, z, w }),
                lossy_scale: vec(v.lossy_scale),
                v: v.clone(),
            });
        }
    }
    zones
}

/// The box branch: 1 inside the falloff-shrunk extents, the least per-axis fade to the edge.
fn box_fraction(z: &Zone, center: [f32; 3], size: [f32; 3], position: PVec3) -> f32 {
    let (d, e) = box_axes(z, center, size, position);
    let inner: [f32; 3] = match z.v.per_axis {
        Some(f) => std::array::from_fn(|i| (e[i] - f[i]).max(0.0)),
        None => e.map(|x| x * (1.0 - z.v.falloff.clamp(0.01, 1.0))),
    };
    if (0..3).all(|i| d[i] <= inner[i]) {
        return 1.0;
    }
    if !(0..3).all(|i| d[i] <= e[i]) {
        return 0.0;
    }
    let axis = |i: usize| if e[i] == inner[i] { 1.0 } else { clamp01(inverse_lerp(e[i], inner[i], d[i])) };
    axis(0).min(axis(1).min(axis(2)))
}

/// port: TriggerRadiation.GetRadiationForPosition — TODO `IgnoreAboveGroundPlayers` (no
/// `IsUnderground` here: every player counts as above ground).
#[crate::probe::hit]
pub fn radiation_for_position(world: &World, z: &Zone, position: PVec3, protection: f32) -> f32 {
    let v = &z.v;
    if v.min_local_height.is_some_and(|h| scale_inv(z.rotation.rotate_inv(position - z.position), z.lossy_scale).y < h)
        || v.ignore_above_ground
    {
        return 0.0;
    }
    if v.use_los && !world.resource::<Physics>().game().line_of_sight(z.position, position, LOS_MASK, 0.0, 0.25, None) {
        return 0.0;
    }
    let fraction = match v.shape {
        Shape::Sphere(r) => {
            let d = if v.increase_near_center { distance(z.position, position) } else { 0.0 };
            inverse_lerp(r, r * (1.0 - v.falloff.clamp(0.01, 1.0)), d)
        }
        Shape::Box { center, size } => box_fraction(z, center, size, position),
    };
    let dose = if v.bypass_armor {
        v.amount
    } else if v.scale_by_armor {
        v.amount * (1.0 - clamp01(protection / (MAX_EXPOSURE_PROTECTION * 100.0)))
    } else {
        (v.amount - protection).clamp(0.0, v.amount)
    };
    dose * fraction
}

fn scale_inv(a: PVec3, s: PVec3) -> PVec3 {
    let d = |x: f32, k: f32| if k != 0.0 { x / k } else { x };
    v3(d(a.x, s.x), d(a.y, s.y), d(a.z, s.z))
}

/// port: BasePlayer.RadiationProtection
#[crate::probe::hit]
pub fn radiation_protection(world: &World, player: Entity) -> f32 {
    let p = crate::combat::protection::base_protection(world, player);
    p[RADIATION_EXPOSURE].clamp(-1.0, MAX_EXPOSURE_PROTECTION) * 100.0
}

/// port: BaseEntity.radiationLevel — the strongest dose among the zones at its world position.
#[crate::probe::hit]
pub fn radiation_level(world: &World, e: Entity) -> f32 {
    let Some(tf) = world.get::<Transform>(e) else { return 0.0 };
    let pos: PVec3 = tf.position.into();
    let fixed = world.get_resource::<RadiationZones>().map(|z| z.0.as_slice()).unwrap_or_default();
    let owned = world.get_resource::<OwnedZones>().into_iter().flat_map(|o| o.0.values().flatten());
    let near: Vec<&Zone> = fixed.iter().chain(owned).filter(|z| reach(z) >= distance(z.position, pos)).collect();
    if near.is_empty() {
        return 0.0;
    }
    let protection = radiation_protection(world, e);
    near.into_iter().map(|z| radiation_for_position(world, z, pos, protection)).fold(0.0, f32::max)
}

/// A bound on how far from its position a zone doses.
fn reach(z: &Zone) -> f32 {
    match z.v.shape {
        Shape::Sphere(r) => r,
        Shape::Box { center, size } => {
            let c = scale(z.lossy_scale, vec(center));
            let e = scale(vec(size) * 0.5, z.lossy_scale);
            distance(c, v3(0.0, 0.0, 0.0)) + distance(e, v3(0.0, 0.0, 0.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sphere(r: f32, falloff: f32, amount: f32) -> Zone {
        Zone {
            v: RadiationVolume {
                amount,
                bypass_armor: false,
                scale_by_armor: false,
                falloff,
                per_axis: None,
                shape: Shape::Sphere(r),
                position: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                lossy_scale: [1.0; 3],
                use_los: false,
                increase_near_center: true,
                min_local_height: None,
                ignore_above_ground: false,
            },
            position: v3(0.0, 0.0, 0.0),
            rotation: Quat::IDENTITY,
            lossy_scale: v3(1.0, 1.0, 1.0),
        }
    }

    #[test]
    fn sphere_fades_in_over_the_falloff_and_protection_subtracts() {
        let world = World::new();
        let z = sphere(60.0, 0.2, 2.0);
        let at = |d: f32, prot: f32| radiation_for_position(&world, &z, v3(d, 0.0, 0.0), prot);
        assert_eq!(at(61.0, 0.0), 0.0);
        assert_eq!(at(30.0, 0.0), 2.0);
        assert!((at(54.0, 0.0) - 1.0).abs() < 1e-5);
        assert_eq!(at(30.0, 5.0), 0.0);
    }
}
