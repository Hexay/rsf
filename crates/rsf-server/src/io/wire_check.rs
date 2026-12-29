//! WireTool's checks on players, entities and wire lines. Not ported: `TriggerMonumentIOArea`
//! (which skips the eyes' Prevent_Building overlap), creative `unlimitedIo`, swimming,
//! vehicles and boat stations (`AllowWireConnections`, `SharesRootParent`: nothing is parented),
//! door line anchors (a line with anchors is refused) and the industrial line of sight.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Bounds;
use rsf_physics::{Vec3, v3};
use serde_json::Value;

use crate::deployable::ctx;
use crate::entity::Transform;
use crate::math::unity::transform::{Local, inverse_transform_point, transform_direction, transform_point};
use rsf_proto::generated::unityengine::Vector3 as PVec3;

/// `WireTool.GetMaxWireLength` (no creative mode).
const MAX_WIRE_LENGTH: f32 = 30.0;

fn chain(world: &World, e: Entity) -> Vec<Local> {
    crate::vehicle::ballista::pose::entity_chain(world, e)
}

fn bounds(world: &World, e: Entity) -> Bounds {
    ctx::prefab(world, e).and_then(|p| p.bounds).unwrap_or(Bounds { center: Vec3::ZERO, extents: Vec3::ZERO })
}

/// `bounds.Expand(amount); bounds.Contains(p)`.
fn contains(b: Bounds, amount: f32, p: Vec3) -> bool {
    let h = amount * 0.5;
    let d = p - b.center;
    d.x.abs() <= b.extents.x + h && d.y.abs() <= b.extents.y + h && d.z.abs() <= b.extents.z + h
}

fn position(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into())
}

/// `BaseEntity.Distance(Vector3)`.
fn distance(world: &World, e: Entity, p: Vec3) -> f32 {
    (position(world, e) - p).length()
}

/// A prefab slot's vector field (`handlePosition`, `handleDirection`).
fn slot_vec(world: &World, e: Entity, slot: usize, input: bool, key: &str) -> Option<Vec3> {
    let f = ctx::prefab(world, e)?.io.clone()?;
    let s = f.get(if input { "inputs" } else { "outputs" })?.as_array()?.get(slot)?.get(key)?.clone();
    let c = |k: &str| s.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    Some(v3(c("x"), c("y"), c("z")))
}

/// The slot's `handlePosition` in world space (`transform.TransformPoint`).
pub fn handle(world: &World, e: Entity, slot: usize, input: bool) -> Option<Vec3> {
    slot_vec(world, e, slot, input, "handlePosition").map(|p| transform_point(&chain(world, e), p))
}

/// `transform.TransformDirection(inputs[slot].handleDirection)`.
pub fn handle_direction(world: &World, e: Entity, slot: usize) -> PVec3 {
    let d = slot_vec(world, e, slot, true, "handleDirection").map_or(Vec3::ZERO, |d| transform_direction(&chain(world, e), d));
    PVec3 { x: d.x, y: d.y, z: d.z }
}

/// `SqrMagnitude(player - point) > 25`: out of reach.
pub fn out_of_reach(world: &World, player: Entity, p: Vec3) -> bool {
    let d = position(world, player) - p;
    d.dot(d) > 25.0
}

/// port: WireTool.CanPlayerUseWires — the held tool is the RPC guard's; `CanBuild` at the player,
/// then no Prevent_Building collider (the map's or an entity's) at the eyes (`OverlapSphere`
/// 0.1 m) but one tagged `IgnoreWireCheck` (the car lift's).
#[crate::probe::hit]
pub fn can_player_use_wires(world: &World, player: Entity) -> bool {
    if !crate::privilege::lookup::can_build(world, player) {
        return false;
    }
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let sphere = rsf_physics::Volume::Sphere { center: eyes, radius: 0.1 };
    let mut map = world.get_resource::<crate::physics::Physics>().map_or_else(Vec::new, |p| p.world.prevent_building(&sphere));
    map.retain(|t| !t.ignore_wire_check);
    let mut entities = crate::building::entity_prevent::overlapping(world, &sphere);
    entities.retain(|(_, t)| !t.ignore_wire_check);
    if map.is_empty() && entities.is_empty() {
        return true;
    }
    tracing::debug!("{player:?}: wires refused: Prevent_Building at the eyes {eyes:?} (map {map:?}, entities {entities:?})");
    false
}

fn can_build_at_entity(world: &World, player: Entity, e: Entity) -> bool {
    let tf = position(world, e);
    let b = bounds(world, e);
    let b = crate::building::defs::Bounds { center: b.center, extents: b.extents };
    let obb = crate::privilege::lookup::obb_of(tf, crate::entity::bounds::rotation_of(world, e), b);
    crate::privilege::lookup::can_build_at(world, player, &obb)
}

/// port: WireTool.CanModifyEntity
#[crate::probe::hit]
pub fn can_modify(world: &World, player: Entity, e: Entity) -> bool {
    can_build_at_entity(world, player, e)
}

/// port: WireTool.CanClearEntity → IOEntity.CanBreakConnection
#[crate::probe::hit]
pub fn can_clear(world: &World, player: Entity, e: Entity) -> bool {
    can_build_at_entity(world, player, e)
}

/// port: WireTool.ValidateLine — points are in the output entity's space, the last at the
/// output, the first at the input.
#[crate::probe::hit]
pub fn validate_line(world: &World, points: &[Vec3], input: Entity, output: Entity, player: Entity) -> bool {
    if points.len() < 2 || points.len() > 18 {
        return false;
    }
    let mut len = 0.0;
    for w in points.windows(2) {
        len += crate::math::unity::distance_v(w[0], w[1]);
        if len > MAX_WIRE_LENGTH {
            return false;
        }
    }
    let last = points[points.len() - 1];
    if !contains(bounds(world, output), 0.5, last) {
        return false;
    }
    let out_chain = chain(world, output);
    let first_world = transform_point(&out_chain, points[0]);
    if !contains(bounds(world, input), 0.5, inverse_transform_point(&chain(world, input), first_world)) {
        return false;
    }
    let last_world = transform_point(&out_chain, last);
    distance(world, player, last_world) <= 5.0 || distance(world, player, first_world) <= 5.0
}
