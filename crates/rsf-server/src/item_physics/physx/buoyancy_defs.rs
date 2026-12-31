//! A held boat's `Buoyancy` as dumped (`<rsf.truth>/buoyancy.json`: prefab path → the component, its
//! baked `pointData` and its `BuoyancyPoint`s; tools/truth), its runtime state, and the boats'
//! `VehicleFixedUpdate` writes that feed it: `MotorRowboat.UpdateDrag` / `buoyancyScale` and the
//! `BaseSubmarine` drag (its climb: `sub_drive`). Without the dump no boat has a Buoyancy and nothing changes.
//! TODO(exact): `IsTransferProtected`; `IsDying`'s sink; ArtificialHeight (only the deep-water checks read it, and those are
//! not modelled).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_unity::unity::transform::Local;
use serde_json::Value;

use super::Scene;
use crate::entity::Networkable;
use crate::truth::Prefabs;

pub(super) const DEFAULT_WATER_IMPACT: &str = "assets/bundled/prefabs/fx/impacts/physics/water-enter-exit.prefab";

/// One `BuoyancyPoint` with its `pointData` entry.
#[derive(Debug, Clone)]
pub(super) struct Point {
    pub local: Vec3,
    pub root_to_point: Vec3,
    pub force: f32,
    pub size: f32,
    pub wave_scale: f32,
    pub wave_frequency: f32,
    pub splash: bool,
}

/// The `Buoyancy` component's serialized fields; a player boat's own copy has its `FlowForceDisabled` changed.
#[derive(Debug, Clone)]
pub(super) struct Def {
    pub scale: f32,
    pub scale_force_with_mass: bool,
    pub do_effects: bool,
    pub required_submerged_fraction: f32,
    pub use_underwater_drag: bool,
    pub underwater_drag: f32,
    pub waves_effect: f32,
    pub flow_force_disabled: bool,
    pub flow_movement_scale: f32,
    pub water_impact: Option<String>,
    /// Its own Transform below the root, root first; empty when that is the root's pose.
    pub nodes: Vec<Local>,
    pub points: Vec<Point>,
    /// `points` indices in `BuoyancyPoint.Start` order: the prefab's pre-order (`$siblings`), else `points` order.
    pub start_order: Vec<usize>,
}

/// The runtime half: what vanilla keeps on `Buoyancy` and its `BuoyancyPoint`s.
#[derive(Debug, Clone)]
pub(super) struct Buoyancy {
    pub scale: f32,
    pub submerged: f32,
    pub time_in_water: f32,
    pub time_out_of_water: f32,
    pub random_offset: Vec<f32>,
    pub was_submerged: Vec<bool>,
    pub artificial_height: bool,
    /// `hadLocalPlayers`
    pub had_players: bool,
    /// The Rigidbody's `linearDamping`, `angularDamping` as last set.
    pub damping: (f32, f32),
    pub default_damping: (f32, f32),
}

fn float(v: Option<&Value>) -> Option<f32> {
    let v = v?;
    v.as_f64().map(|x| x as f32).or_else(|| u32::from_str_radix(v.as_str()?, 16).ok().map(f32::from_bits))
}

/// A vector: `[x, y, z]` hex strings.
fn vec(v: Option<&Value>) -> Option<Vec3> {
    let a = v?.as_array()?;
    Some(v3(float(a.first())?, float(a.get(1))?, float(a.get(2))?))
}

/// `$nodes`, empty when every one lies on the root.
fn nodes(v: &Value) -> Option<Vec<Local>> {
    let node = |n: &Value| {
        let q = n.get("localRotation")?.as_array()?;
        let rotation = rsf_physics::quat(float(q.first())?, float(q.get(1))?, float(q.get(2))?, float(q.get(3))?);
        Some(Local { position: vec(n.get("localPosition"))?, rotation, scale: vec(n.get("localScale"))? })
    };
    let all = v.get("$nodes")?.as_array()?.iter().map(node).collect::<Option<Vec<_>>>()?;
    let root = Local { position: Vec3::ZERO, rotation: rsf_physics::Quat::IDENTITY, scale: Vec3::ONE };
    Some(if all.iter().all(|n| *n == root) { Vec::new() } else { all })
}

/// The prefab's Buoyancy on its root Rigidbody (`rigidBody` "").
fn parse_def(prefab: &Value) -> Option<Def> {
    let v = prefab.get("buoyancy")?.as_array()?.iter().find(|b| b.get("rigidBody").and_then(Value::as_str) == Some(""))?;
    let f = |k: &str, d: f32| float(v.get(k)).unwrap_or(d);
    let b = |k: &str, d: bool| v.get(k).and_then(Value::as_bool).unwrap_or(d);
    let data = v.get("pointData")?.as_array()?;
    let pts = v.get("points")?.as_array()?;
    if data.len() != pts.len() {
        return None;
    }
    let points = data
        .iter()
        .zip(pts)
        .map(|(d, p)| {
            Some(Point {
                local: vec(d.get("localPosition"))?,
                root_to_point: vec(d.get("rootToPoint"))?,
                force: float(p.get("buoyancyForce"))?,
                size: float(p.get("size"))?,
                wave_scale: float(p.get("waveScale"))?,
                wave_frequency: float(p.get("waveFrequency"))?,
                splash: p.get("doSplashEffects").and_then(Value::as_bool)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let siblings: Option<Vec<Vec<u64>>> =
        pts.iter().map(|p| p.get("$siblings")?.as_array()?.iter().map(Value::as_u64).collect()).collect();
    let mut start_order: Vec<usize> = (0..points.len()).collect();
    if let Some(s) = siblings {
        // lexicographic sibling chains = pre-order; stable, so a point listed twice keeps `points` order
        start_order.sort_by(|&a, &b| s[a].cmp(&s[b]));
    }
    Some(Def {
        scale: f("buoyancyScale", 1.0),
        scale_force_with_mass: b("scaleForceWithMass", false),
        do_effects: b("doEffects", true),
        required_submerged_fraction: f("requiredSubmergedFraction", 0.5),
        use_underwater_drag: b("useUnderwaterDrag", false),
        underwater_drag: f("underwaterDrag", 2.0),
        waves_effect: f("wavesEffect", 1.0),
        flow_force_disabled: b("FlowForceDisabled", false),
        flow_movement_scale: f("flowMovementScale", 1.0),
        water_impact: v.get("waterImpacts").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        nodes: nodes(v).unwrap_or_default(),
        points,
        start_order,
    })
}

type Defs = HashMap<String, Arc<Def>>;

/// buoyancy.json by truth dir, parsed once per process (a leaked table; tests share it).
static LOADED: Mutex<Vec<(PathBuf, &'static Defs)>> = Mutex::new(Vec::new());

fn defs(world: &World) -> &'static Defs {
    let truth = world.resource::<crate::config::ServerConfig>().truth.clone();
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, d)) = loaded.iter().find(|(p, _)| *p == truth) {
        return d;
    }
    let path = truth.join("buoyancy.json");
    let parsed: Defs = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("prefabs")?.as_object().map(|o| o.iter().filter_map(|(k, v)| Some((k.to_lowercase(), Arc::new(parse_def(v)?)))).collect()))
        .unwrap_or_default();
    if parsed.is_empty() {
        tracing::debug!("{}: no Buoyancy dump; boats get no buoyancy", path.display());
    }
    let d: &'static Defs = Box::leak(Box::new(parsed));
    loaded.push((truth, d));
    d
}

/// `e`'s Buoyancy definition: a held player boat's own, else its prefab's, if dumped.
pub(super) fn of(world: &World, e: Entity) -> Option<Arc<Def>> {
    if let Some(own) = world.get_non_send::<Scene>().and_then(|s| s.player_boats.get(&e)) {
        return Some(own.def.clone());
    }
    let path = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?.path.to_lowercase();
    defs(world).get(&path).cloned()
}

/// Sets the body's damping and remembers it (vanilla reads `rigidBody.linearDamping` back).
pub(super) fn set_damping(s: &mut Scene, e: Entity, id: u32, linear: f32, angular: f32) {
    s.world.set_damping(id, linear, angular);
    if let Some(st) = s.buoyancy.get_mut(&e) {
        st.damping = (linear, angular);
    }
}

/// The physics half of each held boat's `VehicleFixedUpdate` at fixed time `now`, before
/// `Buoyancy.Cycle`.
pub(super) fn vehicle_drag(world: &mut World, now: f32) {
    for (e, id, _, rb) in super::buoyancy_start::held(world) {
        let Some(info) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { continue };
        let (rowboat, sub) = (info.fields.vehicle.as_ref().and_then(|v| v.rowboat_drag), info.is("BaseSubmarine"));
        if let Some(d) = rowboat {
            motor_rowboat(world, e, id, d);
        } else if sub && submarine(world, e, id, rb.drag) {
            super::sub_collision::deal(world, e, now);
        } else if super::player_boat::is(world, e) {
            let site = crate::deployable::small_engine::BOAT_STEP_SITE;
            crate::rand::with_span(world, site, |world| super::player_boat_step::fixed_update(world, e, id, now, rb.mass));
        }
    }
}

/// port: MotorRowboat.UpdateDrag, then `VehicleFixedUpdate`'s live `buoyancyScale`.
#[crate::probe::hit]
fn motor_rowboat(world: &mut World, e: Entity, id: u32, d: crate::truth::vehicle::RowboatDrag) {
    use rsf_unity::mathf::inverse_lerp_exact as inverse_lerp;
    let on = crate::entity::state_port::has_flag(world, e, crate::base::flags::ON);
    let health = crate::combat::health_port::health_fraction(world, e);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Some(submerged) = s.buoyancy.get(&e).map(|b| b.submerged) else { return };
    let st = s.world.state(id);
    let v = st.v;
    let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
    let sqr_2d = (f64::from(v[0]) * f64::from(v[0]) + f64::from(v[2]) * f64::from(v[2])) as f32;
    let angular = d.angular_base * if on { 1.0 } else { d.engine_off_angular } + d.angular_velocity * inverse_lerp(0.0, 2.0, sqr_2d);
    let drag = if on { d.water } else { d.water * d.engine_off_water };
    let mut linear = d.land + drag * inverse_lerp(0.0, 1.0, submerged);
    if d.off_axis > 0.0 {
        let forward = rsf_physics::vanilla::rotate_managed(q, v3(0.0, 0.0, 1.0));
        let along = rsf_unity::arr::dot([forward.x, forward.y, forward.z],rsf_unity::arr::normalized(v));
        linear += inverse_lerp(0.98, 0.92, along) * d.off_axis * submerged;
    }
    set_damping(&mut s, e, id, linear, angular);
    let speed_2d = (f64::from(sqr_2d)).sqrt() as f32;
    let boost = if on { inverse_lerp(1.0, 10.0, speed_2d) * 0.5 * health } else { 0.0 };
    if let Some(b) = s.buoyancy.get_mut(&e) {
        b.scale = (1.0 + boost) * (1.0 - 0.3 * (1.0 - health));
    }
}

/// port: BaseSubmarine.VehicleFixedUpdate's drag: `IsMovingOrOn` (not asleep, or on) sets
/// `ArtificialHeight` and `normalDrag` with a driver, `highDrag` (Awake's drag × 2.5) without.
/// Returns `IsMovingOrOn`.
#[crate::probe::hit]
fn submarine(world: &mut World, e: Entity, id: u32, normal: f32) -> bool {
    let moving_or_on = !crate::entity::state_port::has_flag(world, e, crate::base::flags::RESERVED7) || crate::entity::state_port::has_flag(world, e, crate::base::flags::ON);
    let driver = moving_or_on && crate::vehicle::has_driver(world, e);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return moving_or_on };
    let Some(b) = s.buoyancy.get_mut(&e) else { return moving_or_on };
    b.artificial_height = moving_or_on;
    if moving_or_on {
        let angular = b.damping.1;
        set_damping(&mut s, e, id, if driver { normal } else { normal * 2.5 }, angular);
    }
    moving_or_on
}

/// port: Buoyancy.UpdateSubmergedState's underwater drag swap.
#[crate::probe::hit]
pub(super) fn underwater_drag(s: &mut Scene, e: Entity, id: u32, submerged: bool, drag: f32) {
    let Some(b) = s.buoyancy.get_mut(&e) else { return };
    let (linear, angular) = if submerged {
        b.default_damping = b.damping;
        (drag, drag)
    } else {
        b.default_damping
    };
    set_damping(s, e, id, linear, angular);
}

/// Drops the state of boats PhysX no longer holds.
pub(super) fn forget_gone(world: &mut World) {
    super::player_boat_sails::forget_gone(world);
    let gone: Vec<Entity> = match world.get_non_send::<Scene>() {
        Some(s) => s.buoyancy.keys().copied().filter(|&e| world.get::<super::PhysxBody>(e).is_none()).collect(),
        None => return,
    };
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        for e in gone {
            s.buoyancy.remove(&e);
            s.player_boats.remove(&e);
        }
    }
    let off: Vec<Entity> = match world.get_non_send::<Scene>() {
        Some(s) => s.buoyancy_off.iter().chain(&s.low_priority).copied().filter(|&e| world.get_entity(e).is_err()).collect(),
        None => return,
    };
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        for e in off {
            s.buoyancy_off.remove(&e);
            s.low_priority.remove(&e);
        }
    }
}
