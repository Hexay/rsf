//! The patrol helicopter's data: truth heli.json (tools/truth HeliDump: PatrolHelicopterAI's and
//! its turrets' serialized fields, the muzzle/rocket tube pose chains) and the heli's view of
//! `TerrainMeta.Path.Monuments` (truth `monuments.<size>.<seed>.json` of the loaded world, list
//! order: position, type, tier, safe zone, `AllowPatrolHeliCrash`, `GetWidest2DBound`; see
//! docs/truth/TRUTH-EXTRACTOR.md § Files). C# field defaults without the files; no world, no monuments.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, quat, v3};
use serde_json::Value;

use crate::math::unity::transform::Local;

pub(crate) fn bits(v: &Value) -> Option<f32> {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits)
}

pub(crate) fn vec(v: &Value) -> Option<PVec3> {
    let a = v.as_array()?;
    Some(v3(bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?))
}

pub(crate) fn rot(v: &Value) -> Option<Quat> {
    let a = v.as_array()?;
    Some(quat(bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?, bits(a.get(3)?)?))
}

/// One door gun (`HelicopterTurret`).
#[derive(Debug, Clone)]
pub struct Turret {
    pub fire_rate: f32,
    pub burst_length: f32,
    pub time_between_bursts: f32,
    pub max_target_range: f32,
    pub lose_target_after: f32,
    /// `muzzleTransform`'s local pose chain (root's child first).
    pub muzzle: Vec<Local>,
}

/// PatrolHelicopterAI's serialized tuning.
#[derive(Debug, Clone)]
pub struct Params {
    pub max_speed: f32,
    pub course_adjust_lerp_time: f32,
    pub wind_force: f32,
    pub wind_frequency: f32,
    pub max_rotation_speed: f32,
    pub terrain_push_force: f32,
    pub obstacle_push_force: f32,
    pub ocean_depth_target_cutoff: f32,
    pub wind_vec: PVec3,
    pub rocket: String,
    pub rocket_napalm: String,
    pub time_between_rockets: f32,
    pub time_between_rockets_orbit: f32,
    /// `PatrolHelicopter.rocket_fire_effect`
    pub rocket_fire_effect: String,
    pub guns: [Turret; 2],
    /// `rocket_tube_left`/`_right` pose chains.
    pub tubes: [Vec<Local>; 2],
    pub anim: super::anim::AnimParams,
    /// `servergibs`' gib source pieces (local position, rotation, name), ServerGib.CreateGibs order.
    pub gibs: Vec<super::wreck::GibPose>,
    /// `servergibs` (the HelicopterDebris prefab).
    pub gib_prefab: String,
    /// `PatrolHelicopter.bulletDamage`
    pub bullet_damage: f32,
}

/// A `MonumentInfo` as the heli filters it.
#[derive(Debug, Clone, Copy)]
pub struct Monument {
    pub position: PVec3,
    pub safe_zone: bool,
    /// Not Mountain/Lighthouse/Lake/WaterWell/Cave/Building, a tier, above the ocean, and
    /// `AllowPatrolHeliCrash` (GetCloseMonument/IsInsideMonument's filter).
    pub crash_site: bool,
    pub widest: f32,
    /// `MonumentType`, `MonumentTier` (flags; −1 = all).
    pub kind: i64,
    pub tier: i64,
}

#[derive(Resource, Debug, Clone)]
pub struct HeliData {
    pub params: Params,
    pub monuments: Vec<Monument>,
}

fn chain(t: &Value, name: &str) -> Vec<Local> {
    t.get(name).map(chain_of).unwrap_or_default()
}

/// A dumped pose chain (HeliDump.ChainOf: root's child first).
pub(crate) fn chain_of(c: &Value) -> Vec<Local> {
    c.as_array().into_iter().flatten().filter_map(|n| {
        Some(Local { position: vec(n.get("position")?)?, rotation: rot(n.get("rotation")?)?, scale: vec(n.get("scale")?)? })
    }).collect()
}

fn turret(g: &Value, t: &Value) -> Turret {
    let f = |k: &str, d: f32| g.get(k).and_then(bits).unwrap_or(d);
    Turret {
        fire_rate: f("fireRate", 0.125),
        burst_length: f("burstLength", 3.0),
        time_between_bursts: f("timeBetweenBursts", 3.0),
        max_target_range: f("maxTargetRange", 300.0),
        lose_target_after: f("loseTargetAfter", 5.0),
        muzzle: g.get("muzzleTransform").and_then(Value::as_str).map(|n| chain(t, n)).unwrap_or_default(),
    }
}

fn params(j: &Value) -> Params {
    let ai = &j["ai"];
    let t = &j["transforms"];
    let f = |k: &str, d: f32| ai.get(k).and_then(bits).unwrap_or(d);
    let s = |k: &str| ai.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    Params {
        max_speed: f("maxSpeed", 25.0),
        course_adjust_lerp_time: f("courseAdjustLerpTime", 2.0),
        wind_force: f("windForce", 5.0),
        wind_frequency: f("windFrequency", 1.0),
        max_rotation_speed: f("maxRotationSpeed", 90.0),
        terrain_push_force: f("terrainPushForce", 100.0),
        obstacle_push_force: f("obstaclePushForce", 100.0),
        ocean_depth_target_cutoff: f("oceanDepthTargetCutoff", 3.0),
        wind_vec: ai.get("windVec").and_then(vec).unwrap_or(PVec3::ZERO),
        rocket: s("rocketProjectile"),
        rocket_napalm: s("rocketProjectile_Napalm"),
        time_between_rockets: f("timeBetweenRockets", 0.2),
        time_between_rockets_orbit: f("timeBetweenRocketsOrbit", 0.5),
        rocket_fire_effect: j["heli"].get("rocket_fire_effect").and_then(Value::as_str).unwrap_or_default().to_owned(),
        guns: [turret(&j["leftGun"], t), turret(&j["rightGun"], t)],
        tubes: [chain(t, "rocket_tube_left"), chain(t, "rocket_tube_right")],
        anim: {
            let a = |k: &str, d: f32| j["anim"].get(k).and_then(bits).unwrap_or(d);
            super::anim::AnimParams {
                degree_max: a("degreeMax", 90.0),
                impact_sway_amount: a("impactSwayAmount", 1.0),
                sway_amount: a("swayAmount", 1.0),
                sway_smoothing_factor: a("swaySmoothingFactor", 0.1),
            }
        },
        gibs: j["gibs"].as_array().into_iter().flatten().filter_map(|g| Some((vec(g.get("position")?)?, rot(g.get("rotation")?)?, super::wreck::gib_name(g)))).collect(),
        gib_prefab: j["heli"].get("servergibs").and_then(Value::as_str).unwrap_or_default().to_owned(),
        bullet_damage: j["heli"].get("bulletDamage").and_then(bits).unwrap_or(20.0),
    }
}

/// MonumentType Cave 0, Building 2, Lighthouse 5, WaterWell 6, Mountain 8, Lake 9.
const NO_CRASH_TYPES: [i64; 6] = [0, 2, 5, 6, 8, 9];

fn monument(m: &Value) -> Option<Monument> {
    let position = m.get("positionBits").and_then(vec)?;
    let size = |k: &str| m.get("boundsSize").and_then(|b| b.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let ty = m.get("type").and_then(Value::as_i64).unwrap_or(2);
    let tier = m.get("tier").and_then(Value::as_i64).unwrap_or(0);
    let allow = m.get("allowPatrolHeliCrash").and_then(Value::as_bool).unwrap_or(false);
    Some(Monument {
        position,
        safe_zone: m.get("isSafeZone").and_then(Value::as_bool).unwrap_or(false),
        crash_site: !NO_CRASH_TYPES.contains(&ty) && tier != 0 && position.y >= rsf_physics::water::OCEAN_LEVEL && allow,
        widest: crate::math::mathf::max(size("x"), size("z")),
        kind: ty,
        tier,
    })
}

fn read(dir: &std::path::Path, name: &str) -> Value {
    std::fs::read_to_string(dir.join(name)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| {
        tracing::warn!("heli: no {name} in {}", dir.display());
        Value::Null
    })
}

pub fn install(world: &mut World) {
    let dir = world.resource::<crate::config::ServerConfig>().truth.clone();
    let heli = read(&dir, "heli.json");
    let mons = match world.get_resource::<crate::world::WorldInfo>() {
        Some(w) => read(&dir, &format!("monuments.{}.{}.json", w.size, w.seed)),
        None => Value::Null,
    };
    let monuments = mons.get("monuments").and_then(Value::as_array).into_iter().flatten().filter_map(monument).collect();
    world.insert_resource(HeliData { params: params(&heli), monuments });
}
