//! `BaseMetalDetector`: while deployed it looks for `MetalDetectorSource`s around its owner every
//! second and tells the owner the distance to the nearest buried spot every 0.25 s
//! (`CL_UpdateNearest`); `RPC_RequestFlag` digs a spot up (`metal_detector_source::detect`).
//! Its state sits in `NetIndex`'s caches: a component added on first use would move the entity's archetype.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::{QueryFilter, Vec3, v3};

use super::explosive::radius::vis_entities;
use super::prefab_is;
use crate::deployable::ctx::Args;
use crate::entity::bounds::position;
use crate::entity::held::{Held, entity_flags, owner_player};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::{cancel, invoke_repeating, pending, rearm};
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetIndex, NetworkDirty, Networkable, body_facing, rpc};
use crate::math::unity::{add_v, distance_v, scale_v, sqr_magnitude, sub_v};
use crate::metal_detector_source::detect;
use crate::net::Outbox;
use crate::physics::Physics;

pub const DETECT_LONG_RANGE: &str = "BaseMetalDetector.DetectLongRange";
pub const SEND_NEAREST_DISTANCE: &str = "BaseMetalDetector.SendNearestDistance";
/// `BaseMetalDetector.DetectLongRangeTick` / `NearestDistanceTick` / `DetectMinMovementDistance`.
pub const DETECT_TICK: f32 = 1.0;
pub const NEAREST_TICK: f32 = 0.25;
const MIN_MOVEMENT: f32 = 1.0;
/// metal_detector.entity's `LongRangeDetectionRange`.
const LONG_RANGE: f32 = 20.0;
const SOURCE_MASK: i32 = 512;
const TERRAIN: i32 = 8_388_608;
const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// `nearestSource` keeps its radius: vanilla's interface reference outlives a killed source.
#[derive(Debug, Clone, Default)]
pub(crate) struct Detector {
    in_range: Vec<Entity>,
    nearest: Option<(Entity, f32)>,
    last_pos: Vec3,
}

fn state(world: &mut World, w: Entity) -> &mut Detector {
    world.resource_mut::<NetIndex>().into_inner().1.detectors.entry(w).or_default()
}

fn nearest(world: &World, w: Entity) -> Option<(Entity, f32)> {
    world.resource::<NetIndex>().1.detectors.get(&w)?.nearest
}

/// port: BaseMetalDetector.OnHeldChanged — after the base's.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, w: Entity) {
    if !prefab_is(world, w, "BaseMetalDetector") {
        return;
    }
    if crate::entity::held_port::is_deployed(world, w) {
        start_detecting(world, w);
    } else {
        stop_detecting(world, w);
    }
}

/// port: BaseMetalDetector.StartDetecting
#[crate::probe::hit]
fn start_detecting(world: &mut World, w: Entity) {
    state(world, w).last_pos = Vec3::ZERO;
    if !pending(world, w, Invoke::DetectLongRange) {
        invoke_repeating(world, w, Invoke::DetectLongRange, 0.0, DETECT_TICK);
        invoke_repeating(world, w, Invoke::SendNearestDistance, 0.0, NEAREST_TICK);
    }
}

/// port: BaseMetalDetector.StopDetecting
/// port: BaseMetalDetector.ClearSources
#[crate::probe::hit]
fn stop_detecting(world: &mut World, w: Entity) {
    cancel(world, w, Invoke::DetectLongRange);
    cancel(world, w, Invoke::SendNearestDistance);
    world.resource_mut::<NetIndex>().1.detectors.remove(&w);
}

/// port: BaseMetalDetector.DetectLongRange
#[crate::probe::hit]
pub fn detect_long_range(world: &mut World, w: Entity) {
    let owner = owner_player(world, w).filter(|&p| crate::entity::player_held::get_held_entity(world, p) == Some(w));
    let Some(player) = owner else { return stop_detecting(world, w) };
    let at = position(world, player).unwrap_or_default();
    if sqr_magnitude(sub_v(at, state(world, w).last_pos)) >= MIN_MOVEMENT * MIN_MOVEMENT {
        detect_sources(world, w, player, at);
    }
    process_detected_sources(world, w);
    rearm(world, w, Invoke::DetectLongRange, DETECT_TICK);
}

/// port: BaseMetalDetector.DetectSources
#[crate::probe::hit]
fn detect_sources(world: &mut World, w: Entity, player: Entity, at: Vec3) {
    let mut found = Vec::new();
    if !crate::entity::player_flags::in_safe_zone(world, player) {
        let center = position(world, w).unwrap_or(at);
        found = vis_entities(world, center, LONG_RANGE + 5.0, SOURCE_MASK);
        found.retain(|&s| detect::is_valid_source(world, s));
    }
    let st = state(world, w);
    st.last_pos = at;
    st.in_range = found;
}

/// port: BaseMetalDetector.ProcessDetectedSources
#[crate::probe::hit]
fn process_detected_sources(world: &mut World, w: Entity) {
    let point = detection_point(world, w);
    let (mut best, mut best_sqr) = (None, f32::INFINITY);
    for s in state(world, w).in_range.clone() {
        for &l in &detect::locations(world, s) {
            let sqr = sqr_magnitude(sub_v(l, point));
            if sqr < best_sqr {
                best_sqr = sqr;
                best = Some((s, detect::radius(world, s)));
            }
        }
    }
    state(world, w).nearest = best;
}

/// port: BaseMetalDetector.SendNearestDistance
/// port: BaseMetalDetector.GetDistanceToCenterOrNearestSubSource
#[crate::probe::hit]
pub fn send_nearest_distance(world: &mut World, w: Entity) {
    rearm(world, w, Invoke::SendNearestDistance, NEAREST_TICK);
    let Some(player) = owner_player(world, w) else { return };
    let (distance, radius) = match nearest(world, w) {
        Some((s, radius)) => {
            let point = detection_point(world, w);
            (distance_v(detect::nearest_position(world, s, point), point), radius)
        }
        None => (f32::INFINITY, 1.0),
    };
    let (Some(conn), Some(id)) = (world.get::<Player>(player).and_then(|p| p.owner), world.get::<Networkable>(w).map(|n| n.id)) else {
        return;
    };
    let name = world.resource::<crate::truth::StringPool>().get("CL_UpdateNearest");
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, Args::new().f32(distance).f32(radius).0);
}

/// port: BaseMetalDetector.GetDetectionPoint — the ground 0.3 m ahead of the owner.
#[crate::probe::hit]
fn detection_point(world: &World, w: Entity) -> Vec3 {
    let Some(player) = owner_player(world, w) else { return position(world, w).unwrap_or_default() };
    let ahead = add_v(position(world, player).unwrap_or_default(), scale_v(body_facing::movement_forward(world, player), 0.3));
    let from = add_v(ahead, scale_v(UP, 0.5));
    let hit = world.resource::<Physics>().world.raycast(from, v3(0.0, -1.0, 0.0), 1.5, &QueryFilter::mask(TERRAIN));
    hit.map_or(ahead, |h| h.point)
}

/// port: BaseMetalDetector.RPC_RequestFlag
#[crate::probe::hit]
pub fn request_flag(world: &mut World, player: Entity, w: Entity, args: &[u8]) -> Result<(), RpcError> {
    if crate::entity::player_flags::in_safe_zone(world, player) {
        return Ok(());
    }
    let Some((source, _)) = nearest(world, w) else { return Ok(()) };
    let p = NetReader::new(args).vector3()?;
    let at = position(world, player).unwrap_or_default();
    if let Some(spot) = detect::verify_scan_position(world, source, at, v3(p.x, p.y, p.z)) {
        detect::detected(world, source, spot);
    }
    Ok(())
}

/// port: BaseMetalDetector.SV_SetSweetspotScanning
#[crate::probe::hit]
pub fn set_sweetspot_scanning(world: &mut World, player: Entity, w: Entity, args: &[u8]) -> Result<(), RpcError> {
    if owner_player(world, w) != Some(player) {
        return Ok(());
    }
    let on = NetReader::new(args).bool()?;
    let Some(mut h) = world.get_mut::<Held>(w) else { return Ok(()) };
    if (h.flags & entity_flags::ON != 0) != on {
        h.flags ^= entity_flags::ON;
        world.entity_mut(w).insert(NetworkDirty);
    }
    Ok(())
}
