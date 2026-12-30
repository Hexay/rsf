//! A station deployed round a sailing boat from its wheel, which goes straight into edit mode (PlayerBoat.cs:723-745, 2315-2395).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::player_boat_edit::can_start_editing;
use crate::base::flags::BUSY;
use crate::building::errors::show_toast;
use crate::building::{pay, valid_point};
use crate::conn::convars;
use crate::deployable::{boat_station_owner, ctx};
use crate::entity::bounds::world_frame;
use crate::entity::inventory::PlayerInventory;
use crate::entity::saved::Restored;
use crate::math::unity::builtins::euler3;
use crate::math::unity::{euler_angles, mul, rotate};

/// `PlayerBoat.BoatBuildingStationItem` (prefab); its deployable is `BoatBuildingStationPrefab`.
const STATION_ITEM: &str = "boatbuildingstation";
const ON_COOLDOWN: (&str, &str) = ("playerboat_cooldown_phrase", "Deploy & Edit is on cooldown.");
const INVALID_LOCATION: (&str, &str) = ("playerboat_invalid_deploy_location_phrase", "Unable to deploy & edit in this location.");

/// The station item and its deployable's prefab.
fn station(world: &World) -> Option<(i32, u32)> {
    let item = world.resource::<crate::truth::items::ItemDefinitions>().by_name(STATION_ITEM)?.itemid;
    let prefab = world.get_resource::<crate::building::BuildingDefs>()?.item_deployables.get(&item)?;
    Some((item, *prefab))
}

/// port: PlayerBoat.DeployAndEdit
#[crate::probe::hit]
pub fn deploy_and_edit(world: &mut World, boat: Entity, player: Entity) -> bool {
    let Some((item, prefab)) = station(world) else { return false };
    let Some((at, rot)) = can_deploy_and_edit(world, boat, player, item, prefab) else { return false };
    let Some(placed) = crate::entity::spawn::create_entity_rotated(world, prefab, at.into(), rot) else { return false };
    crate::entity::network::send_network_update(world, placed);
    boat_station_owner::on_placed(world, placed, player);
    let effect = world.resource::<crate::building::BuildingDefs>().get(prefab).and_then(|c| c.deployable.as_ref()?.place_effect.clone());
    if let Some(fx) = effect {
        crate::combat::effects::run_at(world, &fx, at, Vec3::UP, 0);
    }
    take_one(world, player, item);
    crate::entity::rpc::command(world, player, "note.inv", &[item.to_string(), "-1".to_owned()]);
    true
}

/// `inventory.Take(null, itemid, 1)`: main, belt, then wear; the item is used up, not split.
fn take_one(world: &mut World, player: Entity, item: i32) {
    let uid = world.get::<PlayerInventory>(player).and_then(|inv| {
        let mut items = inv.containers.0.iter().flat_map(|c| &c.items);
        items.find(|i| i.itemid == item).map(|i| i.uid)
    });
    if let Some(uid) = uid {
        pay::use_item(world, player, uid);
    }
}

/// port: PlayerBoat.CanDeployAndEdit — every check on, with toasts, as the wheel asks.
#[crate::probe::hit]
fn can_deploy_and_edit(world: &mut World, boat: Entity, player: Entity, item: i32, prefab: u32) -> Option<(Vec3, Quat)> {
    if !convars::flag(world, "playerboat.editenabled", true) {
        return None;
    }
    if is_on_deploy_and_edit_cool_down(world, boat) {
        show_toast(world, player, ON_COOLDOWN, &[]);
        return None;
    }
    let aboard = crate::parent::of(world, player).is_some_and(|p| p.entity == boat);
    let anywhere = convars::flag(world, "playerboat.deployandeditanywhere", false);
    if !aboard
        || !crate::loot::pickup::can_interact(world, player)
        || (!anywhere && crate::deep_sea::is_entity_inside_deep_sea(world, boat))
        || pay::get_amount(world, player, item) <= 0
        || !can_start_editing(world, boat, player, true)
    {
        return None;
    }
    let (at, rot) = deploy_and_edit_position_rotation(world, boat);
    if !anywhere && !valid_point::is_valid_point_for_entity(world, prefab, at, rot, boat) {
        show_toast(world, player, INVALID_LOCATION, &[]);
        return None;
    }
    Some((at, rot))
}

/// port: PlayerBoat.IsOnDeployAndEditCoolDown — `GlobalEditFinishUseInterval` is 0.
#[crate::probe::hit]
fn is_on_deploy_and_edit_cool_down(world: &World, boat: Entity) -> bool {
    ctx::has(world, boat, BUSY)
}

/// port: PlayerBoat.GetDeployAndEditPositionRotation
#[crate::probe::hit]
fn deploy_and_edit_position_rotation(world: &World, boat: Entity) -> (Vec3, Quat) {
    let (at, rot) = world_frame(world, boat);
    let edit = world.get::<Restored>(boat).and_then(|r| r.0.player_boat.as_deref());
    let (pos, euler) = edit.map_or((Vec3::ZERO, Vec3::ZERO), |b| {
        let (p, r) = (&b.last_edit_local_pos, &b.last_edit_local_rot);
        (v3(p.x, p.y, p.z), v3(r.x, r.y, r.z))
    });
    let level = v3(at.x, rsf_physics::water::OCEAN_LEVEL, at.z);
    let yaw = euler3(0.0, euler_angles(rot).y, 0.0);
    (level + rotate(yaw, pos), mul(yaw, euler3(euler.x, euler.y, euler.z)))
}
