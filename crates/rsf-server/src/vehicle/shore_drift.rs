//! `BaseBoat.CheckDriftToShore`: an unattended boat far from shore jumps up to
//! `drift_speed × 120` m towards it every 120 s once its timer is past 7200 s. The direction and
//! distance come from the world's coarse shore map (`rsf_vehicle::shore`, [`ShoreMap`]); the blocking
//! sweep is ours' physics. See docs/server/VEHICLES.md § Shore drift.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use rsf_vehicle::shore::Shore;

use crate::base::flags;
use crate::entity::bounds::position;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::math::distance_field::job_workers;
use crate::truth::Prefabs;
use crate::world::layers::TerrainLayers;
use crate::world::shore_map;

pub const CHECK: &str = "BaseBoat.CheckDriftToShore";
const TRACE_MASK: i32 = 1_235_583_233;

/// `BaseBoat.secondsUntilShoreDrift` / `secondsBetweenShoreDrift`: private statics the
/// `baseboat.seconds_*_shore_drift` commands set.
#[derive(Resource, Debug, Clone, Copy)]
pub struct DriftSeconds {
    pub until: i32,
    pub between: i32,
}

impl Default for DriftSeconds {
    fn default() -> Self {
        Self { until: 7200, between: 120 }
    }
}

fn seconds(world: &World) -> DriftSeconds {
    world.get_resource::<DriftSeconds>().copied().unwrap_or_default()
}

fn set_seconds(world: &mut World, v: &serde_json::Value, f: fn(&mut DriftSeconds, i32)) -> Result<(), String> {
    let n = v.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("not an int: {v}"))?;
    let mut s = seconds(world);
    f(&mut s, n);
    world.insert_resource(s);
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Static {
        path: "BaseBoat.secondsUntilShoreDrift",
        read: |w| crate::probe::V::Int(seconds(w).until.into()),
        set: Some(|w, v| set_seconds(w, v, |s, n| s.until = n)),
    }
}

crate::probe::inventory::submit! {
    crate::watch::Static {
        path: "BaseBoat.secondsBetweenShoreDrift",
        read: |w| crate::probe::V::Int(seconds(w).between.into()),
        set: Some(|w, v| set_seconds(w, v, |s, n| s.between = n)),
    }
}

/// The loaded world's shore map ([`load`]).
#[derive(Resource, Debug)]
pub struct ShoreMap(pub Shore);

/// Sets `shoreDriftTimer` to read 0 at `zero` (the invoke clock's time): `Vehicle::shore_drift_zero`.
fn set_zero(world: &mut World, e: Entity, zero: f32) {
    if let Some(mut v) = world.get_mut::<super::Vehicle>(e) {
        v.shore_drift_zero = zero;
    }
}

/// The world's shore map: truth's dump of it, else worked out from the map's `layers` (`world::shore_map`).
pub fn load(world: &mut World, layers: Option<&TerrainLayers>) {
    let Some(w) = world.get_resource::<crate::world::WorldInfo>() else { return };
    let file = world.resource::<crate::config::ServerConfig>().truth.join(format!("shore.{}.{}.bin", w.size, w.seed));
    let shore = match (file.exists(), layers) {
        (false, Some(layers)) => {
            let started = std::time::Instant::now();
            let shore = shore_map::of_world(w.seed, &w.height, layers, job_workers());
            tracing::info!("shore map worked out in {:.1} s", started.elapsed().as_secs_f32());
            Ok(shore)
        }
        _ => Shore::load(&file),
    };
    match shore {
        Ok(s) => {
            world.insert_resource(ShoreMap(s));
        }
        Err(e) => tracing::warn!("shore map: {e} (boats do not drift to shore; spawn populations skip MaxDistanceFromWater)"),
    }
}

/// port: BaseBoat.ServerInit's drift timer: a fresh boat's `shoreDriftTimer = 0` and
/// `InvokeRandomized(CheckDriftToShore, 7200, 120, 12)`; under `isLoadingSave`, `BaseBoat.Load`'s
/// saved `shoreDriftTimerValue` as of now (its invoke: lockstep's start table).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    if world.contains_resource::<crate::stability::LoadingSave>() {
        let saved = world.get::<Restored>(e).and_then(|r| r.0.base_boat.as_ref()).map_or(0.0, |b| b.shore_drift_timer_value);
        set_zero(world, e, now - saved);
        return;
    }
    set_zero(world, e, now);
    let s = seconds(world);
    invoke_randomized(world, e, CHECK, s.until as f32, s.between as f32, s.between as f32 * 0.1);
}

fn timer(world: &World, e: Entity, now: f32) -> f32 {
    world.get::<super::Vehicle>(e).map_or(0.0, |v| now - v.shore_drift_zero)
}

/// port: BaseBoat.Save — `baseBoat.shoreDriftTimerValue = shoreDriftTimer.PassedSince(cachedTime.Time)`.
/// Runs after `persist::clocks::advance` (which moves a record's), as `save_balloon`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, time: f32, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if !super::prefab(world, e).is_some_and(|i| i.is("BaseBoat")) {
        return;
    }
    msg.base_boat.get_or_insert_with(Default::default).shore_drift_timer_value = timer(world, e, time);
}

fn reset_timer(world: &mut World, e: Entity, now: f32) {
    set_zero(world, e, now);
}

/// port: BaseEntity.WaterFactor — `WaterLevel.Factor(WorldSpaceBounds().ToBounds())` over the
/// water at rest (no waves, no water volumes).
#[crate::probe::hit]
pub(crate) fn water_factor(world: &World, e: Entity) -> f32 {
    let Some(obb) = crate::entity::bounds::world_bounds(world, e) else { return 0.0 };
    let half_y = (obb.right.y * obb.extents.x).abs() + (obb.up.y * obb.extents.y).abs() + (obb.forward.y * obb.extents.z).abs();
    let (min, max) = (obb.position.y - half_y, obb.position.y + half_y);
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(obb.position.x, obb.position.z));
    let layers = world.get_resource::<crate::world::layers::TerrainLayers>();
    let level = layers.map_or(rsf_physics::water::OCEAN_LEVEL, |l| l.water_level(obb.position.x, obb.position.z));
    if min > level || max < terrain - 1.0 { 0.0 } else { crate::math::mathf::inverse_lerp(min, max, level) }
}

/// port: BaseNetworkable.HasConnections(Vector3) — a subscriber on the small-range group there.
#[crate::probe::hit]
fn has_connections(world: &World, p: PVec3) -> bool {
    let terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p.x, p.z));
    let grid = world.resource::<crate::entity::visibility::VisibilityGrid>();
    let g = grid.group_id(p.into(), terrain, crate::entity::visibility::NetworkRange::Small);
    !world.resource::<crate::entity::groups::Groups>().subscribers(g).is_empty()
}

/// Why the check stopped, as vanilla's `lastDriftCheckStatus`; `None` = it drifted.
fn blocked(world: &mut World, e: Entity, now: f32) -> Option<&'static str> {
    if super::player_boat_anchored::drift_delayed(world, e) {
        return Some("Drift delay active");
    }
    if timer(world, e, now) < seconds(world).until as f32 - 1.0 {
        return Some("Was too soon");
    }
    let reset = if flags::has(world, e, flags::ON) {
        Some("Was on")
    } else if super::seats_of(world, e).into_iter().any(|s| super::mount::mounted_on(world, s).is_some()) {
        Some("Players were on boat")
    } else if super::parent_of(world, e).is_some() {
        Some("Was parented")
    } else if crate::combat::state::is_dead(world, e) {
        Some("Is dead")
    } else if water_factor(world, e) < 0.1 {
        Some("Not in water")
    } else if world.get_resource::<ShoreMap>().is_none() {
        Some("No terrain tex")
    } else {
        None
    };
    if reset.is_some() {
        reset_timer(world, e, now);
    }
    reset
}

/// `BaseBoat.lastDriftCheckStatus` (only `GetDriftStatus` reads it): "Never checked" until a check sets one.
fn drift_status(world: &World, e: Entity) -> Option<String> {
    let v = world.get::<super::Vehicle>(e).filter(|_| super::prefab(world, e).is_some_and(|i| i.is("BaseBoat")))?;
    Some(v.drift_status.clone().unwrap_or_else(|| "Never checked".to_owned()))
}

fn set_drift_status(world: &mut World, e: Entity, s: String) -> Result<(), String> {
    world.get_mut::<super::Vehicle>(e).ok_or("no Vehicle")?.drift_status = Some(s);
    Ok(())
}

/// port: BaseBoat.CheckDriftToShore (`DriftDelayed` is PlayerBoat's, the kinematic check
/// PlayerBoat's and Tugboat's: neither runs here).
#[crate::probe::hit]
pub fn check_drift_to_shore(world: &mut World, e: Entity) {
    if !crate::conn::convars::flag(world, "baseboat.do_shore_drift", true) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let status = match blocked(world, e, now) {
        Some(s) => Some(s.to_owned()),
        None => match position(world, e) {
            None => None,
            Some(p) if has_connections(world, p) => Some("Players were nearby".to_owned()),
            Some(p) => drift(world, e, p, now),
        },
    };
    if let Some(s) = status {
        tracing::trace!(target: "rsf_server::validate", "boat {:?} shore drift: {s}", world.get::<Networkable>(e).map(|n| n.id.0));
        let _ = set_drift_status(world, e, s);
    }
}

/// The drift's status; `None` inside the deep sea (vanilla returns before setting one).
fn drift(world: &mut World, e: Entity, pos: PVec3, now: f32) -> Option<String> {
    let map = &world.resource::<ShoreMap>().0;
    let p = [pos.x, pos.y, pos.z];
    if map.in_deep_sea(p) {
        return None;
    }
    let (dir, dist) = map.coarse_vector(p);
    let net = world.get::<Networkable>(e)?;
    let id = net.id.0;
    let b = world.resource::<Prefabs>().get(net.prefab_id)?.bounds?;
    let radius = b.extents.x.max(b.extents.y.max(b.extents.z)) + 2.0;
    let travel = crate::conn::convars::float(world, "baseboat.drift_speed", 1.0) * seconds(world).between as f32;
    let near = 2.0 * radius;
    if dist < near {
        reset_timer(world, e, now);
        return Some("Was near shore already".to_owned());
    }
    let dir = v3(dir[0], dir[1], dir[2]);
    let base = pos + b.center;
    let mut target = base + dir * travel;
    let mut hits = Vec::new();
    world.resource::<Physics>().game().trace_all_unordered(base + dir * (radius + 1.0), dir, radius, travel - radius, TRACE_MASK, Some(id), &mut hits);
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    for h in hits {
        let owner = (h.owner != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(h.owner)).copied()).flatten();
        if owner.is_some_and(|o| crate::children::has_entity_in_parents(world, o, e)) {
            continue;
        }
        if h.distance <= near {
            // TODO(exact): "Was blocked by {parent name}:{collider name} at {position}": ours' hits carry no transform names
            return Some("Was blocked".to_owned());
        }
        target = h.point - dir * near;
        target.y = pos.y + b.center.y;
        break;
    }
    let to = target - b.center;
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = to.into();
    }
    crate::entity::colliders::move_colliders(world, e);
    crate::entity::network::try_schedule_group_update(&mut world.entity_mut(e), now);
    crate::entity::network::send_network_update_position(world, e);
    tracing::debug!(target: "rsf_server::validate", "boat {id} drifted to shore: {pos:?} -> {to:?}");
    // TODO(exact): `{0:F0}` rounds a midpoint away from zero, Rust's `{:.0}` to even
    Some(format!("Drifted {:.0}m", crate::math::unity::distance_v(pos, to)))
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "lastDriftCheckStatus",
        read: |w, e| drift_status(w, e).map(crate::probe::V::Str),
        set: Some(|w, e, v| set_drift_status(w, e, v.as_str().ok_or_else(|| format!("not a string: {v}"))?.to_owned())),
    }
}

crate::probe::inventory::submit! {
    // only PlayerBoat's anchor sets it (SetDriftDelayAmount)
    crate::watch::Field {
        path: "driftDelayedUntil",
        read: |w, e| {
            let boat = w.get::<super::Vehicle>(e).filter(|_| super::prefab(w, e).is_some_and(|i| i.is("BaseBoat")))?;
            Some(boat.drift_delayed_until.into())
        },
        set: Some(|w, e, v| {
            let until = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("not a time: {v}"))?;
            w.get_mut::<super::Vehicle>(e).ok_or("no Vehicle")?.drift_delayed_until = until;
            Ok(())
        }),
    }
}
