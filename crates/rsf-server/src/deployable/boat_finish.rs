//! `BoatBuildingStation.FinishBuilding`'s boat: what a valid one needs, where it stands and what it is made of
//! (BoatBuildingStation.cs:660-700, 1044-1320). The `PlayerBoat`'s own side: `vehicle::player_boat`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::{boat_station, ctx};
use crate::base::flags::ON;
use crate::entity::bounds::{transform_rotation, world_bounds};
use crate::math::unity::{angle_axis, cross_v, matrix, mul, multiply_point_3x4, normalized_v};
use crate::truth::boat_fields::StationFields;

/// `PlayerBoat.MaxBlockCount` / `MaxDeployableCount` (server vars, defaults); 0 or less: no limit.
const MAX_BLOCK_COUNT: i32 = 180;
const MAX_DEPLOYABLE_COUNT: i32 = 120;

/// `BoatBuildingStation.BoatValidationStatus`, a valid boat's as `Ok`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    NoBlocks,
    TooManyBlocks,
    MultipleBuildings,
    TooManyDeployables,
    MissingItem,
    NoPropulsion,
}

fn fields(world: &World, station: Entity) -> Option<&StationFields> {
    ctx::prefab(world, station)?.fields.base.boat_station.as_ref()
}

/// port: BoatBuildingStation.FinishBuilding(BasePlayer) — a valid boat or an empty area closes edit mode.
/// TODO(exact): `WakeUpDroppedItemsInBuildArea`.
#[crate::probe::hit]
pub fn finish_building(world: &mut World, e: Entity, player: Option<Entity>) -> bool {
    if boat_station::is_on_edit_finish_cooldown(world, e) {
        return false;
    }
    boat_station::set_cached_wheel(world, e, None);
    boat_station::start_cooldown(world, e);
    if !ctx::has(world, e, ON) {
        return true;
    }
    let blocks = boat_station::boat_blocks(world, e);
    let deployed = boat_station::get_deployed_entities(world, e, 1.5);
    let valid = valid_boat(world, e, &blocks, &deployed).is_ok();
    let done = valid || (blocks.is_empty() && deployed.is_empty());
    if done {
        ctx::set(world, e, ON, false);
        let boat = if valid { create_boat(world, e, &blocks, &deployed) } else { None };
        let owner = player.and_then(|p| world.get::<crate::entity::player::Player>(p)).map(|p| p.userid);
        if let (Some(boat), Some(owner)) = (boat, owner) {
            super::signs::access::set_owner(world, boat, owner);
        }
        boat_station::stop_auto_close_invoke(world, e);
    }
    boat_station::un_stick_explosives(world, e);
    done
}

/// port: BoatBuildingStation.ValidBoat
#[crate::probe::hit]
fn valid_boat(world: &World, station: Entity, blocks: &[Entity], deployables: &[Entity]) -> Result<(), Invalid> {
    validate_boat_blocks(world, blocks)?;
    validate_boat_deployables(world, deployables)?;
    has_required_items(world, station, deployables)?;
    has_propulsion(world, station, deployables)
}

fn over(world: &World, count: usize, convar: &str, default: i32) -> bool {
    let max = crate::conn::convars::int(world, convar, default);
    max > 0 && i32::try_from(count).unwrap_or(i32::MAX) > max
}

/// port: BoatBuildingStation.ValidateBoatBlocks
#[crate::probe::hit]
fn validate_boat_blocks(world: &World, blocks: &[Entity]) -> Result<(), Invalid> {
    if blocks.is_empty() {
        return Err(Invalid::NoBlocks);
    }
    if over(world, blocks.len(), "playerboat.maxblockcount", MAX_BLOCK_COUNT) {
        return Err(Invalid::TooManyBlocks);
    }
    if !is_singular_building(world, blocks) {
        return Err(Invalid::MultipleBuildings);
    }
    Ok(())
}

/// port: BoatBuildingStation.IsSingularBuilding — a block without a building fails it.
#[crate::probe::hit]
fn is_singular_building(world: &World, blocks: &[Entity]) -> bool {
    let mut ids = blocks.iter().map(|&b| crate::privilege::decay_entity_port::get_building(world, b));
    let Some(first) = ids.next() else { return true };
    first.is_some() && ids.all(|id| id == first)
}

/// port: BoatBuildingStation.ValidateBoatDeployables
#[crate::probe::hit]
fn validate_boat_deployables(world: &World, deployables: &[Entity]) -> Result<(), Invalid> {
    if over(world, deployables.len(), "playerboat.maxdeployablecount", MAX_DEPLOYABLE_COUNT) {
        return Err(Invalid::TooManyDeployables);
    }
    Ok(())
}

/// port: BoatBuildingStation.HasRequiredItems
#[crate::probe::hit]
fn has_required_items(world: &World, station: Entity, ents: &[Entity]) -> Result<(), Invalid> {
    let all = fields(world, station).is_some_and(|f| f.required_items.iter().all(|i| has_required_item(world, i, ents)));
    if all { Ok(()) } else { Err(Invalid::MissingItem) }
}

/// port: BoatBuildingStation.HasPropulsion
#[crate::probe::hit]
fn has_propulsion(world: &World, station: Entity, ents: &[Entity]) -> Result<(), Invalid> {
    let any = fields(world, station).is_some_and(|f| f.propulsion_items.iter().any(|i| has_required_item(world, i, ents)));
    if any { Ok(()) } else { Err(Invalid::NoPropulsion) }
}

/// port: BoatBuildingStation.HasRequiredItem — `item` by shortname.
#[crate::probe::hit]
fn has_required_item(world: &World, item: &str, ents: &[Entity]) -> bool {
    let prefab = world.resource::<crate::truth::items::ItemDefinitions>().by_name(item).and_then(|d| {
        world.get_resource::<crate::building::defs::BuildingDefs>()?.item_deployables.get(&d.itemid)
    });
    prefab.is_some_and(|&id| ents.iter().any(|&e| ctx::prefab(world, e).is_some_and(|p| p.id == id)))
}

/// port: BoatBuildingStation.CreateBoat
#[crate::probe::hit]
fn create_boat(world: &mut World, station: Entity, blocks: &[Entity], ents: &[Entity]) -> Option<Entity> {
    let path = &fields(world, station)?.boat_prefab;
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(path)?;
    let rotation = calculate_boat_forward(world, ents, station);
    let (center, half_extents) = get_boat_blocks_obb_extents(world, blocks, crate::math::unity::rotate(rotation, v3(0.0, 0.0, 1.0)));
    let at = v3(center.x, rsf_physics::water::OCEAN_LEVEL, center.z);
    let boat = crate::entity::spawn::create_entity_rotated(world, prefab, at.into(), rotation)?;
    crate::vehicle::player_boat::on_created_at_bbs(world, boat, station);
    crate::vehicle::player_boat::init(world, boat, blocks, ents, half_extents);
    Some(boat)
}

/// port: BoatBuildingStation.CalculateBoatForward
#[crate::probe::hit]
fn calculate_boat_forward(world: &World, ents: &[Entity], station: Entity) -> Quat {
    match ents.iter().find(|&&e| ctx::is(world, e, "SteeringWheel")) {
        Some(&wheel) => transform_rotation(world, wheel),
        None => mul(transform_rotation(world, station), angle_axis(180.0, v3(0.0, 1.0, 0.0))),
    }
}

/// port: BoatBuildingStation.GetBoatBlocksOBBExtents — center and half extents.
#[crate::probe::hit]
pub fn get_boat_blocks_obb_extents(world: &World, blocks: &[Entity], forward: Vec3) -> (Vec3, Vec3) {
    const CORNERS: [[f32; 3]; 4] = [[-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [1.0, 1.0, -1.0], [1.0, 1.0, 1.0]];
    let boxes = blocks.iter().filter_map(|&b| world_bounds(world, b));
    let points: Vec<Vec3> = boxes.flat_map(|o| CORNERS.map(|[x, y, z]| o.get_point(x, y, z))).collect();
    get_obb_extents(&points, forward)
}

/// port: BoatBuildingStation.GetOBBExtents — center and half extents.
#[crate::probe::hit]
fn get_obb_extents(points: &[Vec3], forward: Vec3) -> (Vec3, Vec3) {
    let forward = normalized_v(forward);
    let right = normalized_v(cross_v(v3(0.0, 1.0, 0.0), forward));
    let rotation = crate::math::unity::look_rotation(forward, cross_v(forward, right));
    let m = matrix::trs(Vec3::ZERO, rotation, Vec3::ONE);
    // `space::inverse` takes and gives columns; a rotation is never singular
    let columns = std::array::from_fn(|c| std::array::from_fn(|r| m[r][c]));
    let Some(inv) = crate::npc::navbuild::space::inverse(&columns) else { return (Vec3::ZERO, Vec3::ZERO) };
    let rows = std::array::from_fn(|r| std::array::from_fn(|c| inv[c][r]));
    let (mut min, mut max) = (v3(f32::MAX, f32::MAX, f32::MAX), v3(f32::MIN, f32::MIN, f32::MIN));
    for &p in points {
        let q = multiply_point_3x4(&rows, p);
        min = v3(min.x.min(q.x), min.y.min(q.y), min.z.min(q.z));
        max = v3(max.x.max(q.x), max.y.max(q.y), max.z.max(q.z));
    }
    (crate::math::unity::rotate(rotation, (min + max) * 0.5), (max - min) * 0.5)
}
