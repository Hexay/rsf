//! `InstantCameraTool`: the picture its owner takes becomes a photo item, whose `PhotoEntity` keeps the JPG.

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_net::{BYTES_MAX, NetError, NetReader};
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::Photo;

use crate::base::slots::Child;
use crate::children::parenting::bone_pose;
use crate::combat::effects::{run_at, run_on};
use crate::deployable::ctx::{is, prefab};
use crate::deployable::signs::jpg::is_valid_jpg;
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::{associated, file_storage, held, held_port};
use crate::gather::give::inventory_give;
use crate::item::give::GiveOptions;
use crate::math::unity::rotate;
use crate::math::unity::transform::{Local, world_position, world_rotation};
use crate::truth::{ItemDefinitions, Prefabs};
use crate::vehicle::ballista::pose::entity_chain;

const MAX_BYTES: usize = 102_400;
/// `ItemOwnershipPhrases.Photographed.token`.
const PHOTOGRAPHED: &str = "ownership.photographed";

struct Fields {
    photo_item: i32,
    width: i32,
    height: i32,
    screenshot_effect: String,
    flash_effect: String,
}

fn fields(world: &World, tool: Entity) -> Option<Fields> {
    let io = prefab(world, tool)?.io.clone()?;
    let text = |k: &str| io.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_owned();
    let int = |k: &str| io.get(k).and_then(serde_json::Value::as_i64).and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
    let photo = text("photoItem");
    let photo_item = world.resource::<ItemDefinitions>().by_name(photo.strip_prefix("item:")?)?.itemid;
    Some(Fields {
        photo_item,
        width: int("resolutionX"),
        height: int("resolutionY"),
        screenshot_effect: text("screenshotEffect"),
        flash_effect: text("flashEffect"),
    })
}

/// port: InstantCameraTool.TakePhoto — `SUMMER_PAPARAZZI` is left out: `BasePlayer.GiveAchievement` gives nothing here.
#[crate::probe::hit]
pub fn take_photo(world: &mut World, player: Entity, tool: Entity, args: &[u8]) -> Result<(), RpcError> {
    let Some(uid) = held_port::get_item(world, tool).filter(|i| i.condition.is_some_and(|c| c.0 > 0.0)).map(|i| i.uid) else {
        return Ok(());
    };
    let kick = |_: NetError| RpcError::InHandler("TakePhoto");
    let Some(jpg) = NetReader::new(args).game_bytes(BYTES_MAX).map_err(kick)? else {
        return Err(RpcError::InHandler("TakePhoto"));
    };
    let Some(f) = fields(world, tool) else { return Ok(()) };
    if jpg.len() > MAX_BYTES || !is_valid_jpg(jpg, f.width, f.height, false) {
        tracing::debug!(target: "rsf_server::validate", "TakePhoto: IsValidJPG failed");
        return Ok(());
    }
    let Some(mut item) = crate::item_create::create(world, f.photo_item, 1) else {
        tracing::error!("Failed to create photo item");
        return Ok(());
    };
    crate::item_create::set_ownership_by(world, &mut item, player, PHOTOGRAPHED);
    let Some(photo) = associated::entity_of(world, &item).filter(|&e| is(world, e, "PhotoEntity")) else {
        associated::on_remove(world, &item);
        tracing::error!("Sub-entity is not a photo");
        return Ok(());
    };
    let steam_id = world.get::<Player>(player).map_or(0, |p| p.userid);
    set_image_data(world, photo, steam_id, jpg);
    if let Err(item) = inventory_give(world, player, item, GiveOptions::None, false) {
        crate::craft::update::drop_item(world, player, item);
    }
    let at = tool_chain(world, player, tool);
    run_at(world, &f.screenshot_effect, position(&at), forward(&at), steam_id);
    if held_port::lights_on(world, tool) {
        let at = flash_chain(world, tool, at);
        run_at(world, &f.flash_effect, position(&at), forward(&at), steam_id);
    }
    held::item_lose_condition(world, player, uid, 1.0);
    Ok(())
}

/// port: InstantCameraTool.OnFlagsChanged — `Reserved5` changed on `tool`: its toggle effect, before the update.
#[crate::probe::hit]
pub fn on_flash_toggled(world: &mut World, tool: Entity) {
    if !is(world, tool, "InstantCameraTool") {
        return;
    }
    let effect = prefab(world, tool).and_then(|p| p.io.as_ref()?.get("flashToggleEffect")?.as_str().map(str::to_owned));
    run_on(world, &effect.unwrap_or_default(), tool, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
}

/// port: PhotoEntity.SetImageData — no update of its own: the item's new owner sends the entity.
#[crate::probe::hit]
fn set_image_data(world: &mut World, photo: Entity, steam_id: u64, data: &[u8]) {
    let image_crc = file_storage::store(world, photo, data, Kind::Jpg, 0);
    if let Some(mut r) = world.get_mut::<Restored>(photo) {
        r.0.photo = Some(Box::new(Photo { photographer_steam_id: steam_id, image_crc, ..Default::default() }));
    }
}

/// The tool's transform on its owner's bone. TODO(exact): the bone's rest pose; a server animator pose is not modelled.
fn tool_chain(world: &mut World, player: Entity, tool: Entity) -> Vec<Local> {
    let bone = world.get::<Child>(tool).map_or(0, |c| c.bone);
    let at = bone_pose(world, player, bone).1;
    let mut chain = entity_chain(world, player);
    chain.push(Local { position: at.pos, rotation: at.rot, scale: Vec3::ONE });
    chain
}

fn flash_chain(world: &World, tool: Entity, mut chain: Vec<Local>) -> Vec<Local> {
    let id = world.get::<crate::entity::Networkable>(tool).map_or(0, |n| n.prefab_id);
    if let Some(p) = world.resource::<Prefabs>().field_poses.get(id, "localFlash") {
        chain.push(Local { position: p.position, rotation: p.rotation, scale: p.lossy_scale });
    }
    chain
}

fn position(chain: &[Local]) -> Vec3 {
    world_position(chain)
}

fn forward(chain: &[Local]) -> Vec3 {
    rotate(world_rotation(chain), rsf_physics::v3(0.0, 0.0, 1.0))
}
