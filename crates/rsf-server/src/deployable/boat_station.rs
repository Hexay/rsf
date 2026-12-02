//! `BoatBuildingStation`: the static stations deep sea islands spawn (truth `IsStatic`) and a
//! station's kill taking the deployables in its build area. Building boats (edit mode, RPCs,
//! `FinishBuilding`'s boat): not ported.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::ctx;
use crate::entity::Transform;
use crate::entity::bounds::transform_rotation;
use crate::math::unity::transform::{Local, local, world_position, world_rotation};

/// `BoatBuildingStation.ServerInit`'s lift: water surface (no waves, no volumes) + 0.57.
const SURFACE_OFFSET: f32 = 0.57;
/// `GetDeployedEntities`' `Vis.Entities` layers: Deployed | Construction.
const DEPLOYED_MASK: i32 = 2_097_408;
/// The `BuildArea` child's local pose (identity rotation) and scale under the station root
/// (vanilla `rsf.dumpnodes`, data/repro/boatstation-area.txt).
const BUILD_AREA_POS: PVec3 = v3(0.0, 2.2, -18.14);
const BUILD_AREA_SCALE: PVec3 = v3(18.0, 10.5, 33.0);

#[crate::probe::hit]
/// port: BoatBuildingStation.ServerInit — a static station outside a save load moves to the
/// water surface. Its flags and edit mode: TODO.
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::prefab(world, e).is_some_and(|p| p.fields.base.boat_station_static) || world.get_resource::<crate::stability::LoadingSave>().is_some() {
        return;
    }
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let y = crate::events::cargo::water_surface(world, p.into()) + SURFACE_OFFSET;
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position.y = y;
    }
    crate::entity::colliders::move_colliders(world, e);
}

/// port: BoatBuildingStation.OnKilled — `KilledDuringWheelFinish` is set only by the steering
/// wheel's finish (unported), so always false here.
#[crate::probe::hit]
pub fn on_killed(world: &mut World, e: Entity) {
    if !ctx::prefab(world, e).is_some_and(|p| p.is("BoatBuildingStation")) {
        return;
    }
    // TODO(exact): FinishBuilding() — an On station builds its boat; an off one only stamps the
    // interaction time and cooldown, moot on an entity being killed.
    kill_all_boat_building_entities(world, e);
}

/// port: BoatBuildingStation.KillAllBoatBuildingEntities
#[crate::probe::hit]
fn kill_all_boat_building_entities(world: &mut World, e: Entity) {
    // TODO(exact): the area's unparented BoatBuildingBlocks (layer 27) DieInstantly first; boat
    // building blocks are not ported.
    for d in get_deployed_entities(world, e, 0.0).into_iter().rev() {
        if !crate::entity::networkable_port::has_parent(world, d) {
            crate::entity::kill::kill(world, d);
        }
    }
}

/// port: BoatBuildingStation.GetDeployedEntities — the build area's entities on the deployed
/// layers, less stations, building blocks and parented ones.
#[crate::probe::hit]
pub fn get_deployed_entities(world: &World, e: Entity, padding: f32) -> Vec<Entity> {
    let Some(obb) = build_area_obb(world, e, padding) else { return Vec::new() };
    let is = |d: Entity, t: &str| ctx::prefab(world, d).is_some_and(|p| p.is(t));
    let mut out = Vec::new();
    for owner in crate::events::misc_port::vis_buffer_obb(world, &obb, DEPLOYED_MASK) {
        if let Some(d) = crate::building::vis::entity_of(world, owner)
            && !out.contains(&d)
        {
            out.push(d);
        }
    }
    out.retain(|&d| {
        !is(d, "BoatBuildingStation") && !is(d, "BuildingBlock") && crate::entity::networkable_port::get_parent_entity(world, d).is_none()
    });
    out
}

/// port: BoatBuildingStation.GetBuildAreaOBB — `OBB(position, lossyScale + 2·padding, rotation)` of
/// the station's `BuildArea` child.
#[crate::probe::hit]
fn build_area_obb(world: &World, e: Entity, padding: f32) -> Option<Obb> {
    let root = world.get::<Transform>(e)?.position.into();
    let chain = [local(root, transform_rotation(world, e)), Local { position: BUILD_AREA_POS, rotation: Quat::IDENTITY, scale: BUILD_AREA_SCALE }];
    let (position, rotation) = (world_position(&chain), world_rotation(&chain));
    let arr = |v: PVec3| [v.x, v.y, v.z];
    let vec = |a: [f32; 3]| v3(a[0], a[1], a[2]);
    let a = rsf_io::shared::build_area_obb(arr(position), arr(BUILD_AREA_SCALE), [rotation.x, rotation.y, rotation.z, rotation.w], padding);
    let [x, y, z, w] = a.rotation;
    Some(Obb::new(vec(a.position), PVec3::ONE, Quat { x, y, z, w }, Bounds::from_size(PVec3::ZERO, vec(a.size))))
}
