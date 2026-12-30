//! `ItemModSign` and `SignContent`: a painted sign, frame or pumpkin that is picked up leaves its pictures to an entity that
//! lives with the item, and takes them back when it is placed. Its fields are its record's `paintableSign`.
//! TODO(exact): a sign loaded without an edit history has a null one in vanilla, and picking it up painted kicks the player.

use bevy_ecs::prelude::*;
use rsf_deploy::signs::{self, Class, Sign};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PaintableSign};

use super::state;
use crate::deployable::ctx;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::{associated, file_storage, held_port};
use crate::item::Item;

/// `GetTextureCRCs`
fn texture_crcs(s: &Sign) -> Vec<u32> {
    if s.class == Class::PhotoFrame { vec![s.overlay_crc] } else { s.texture_ids.clone().unwrap_or_default() }
}

/// port: Signage.OnPickedUpPreItemMove
/// port: PhotoFrame.OnPickedUpPreItemMove
/// port: CarvablePumpkin.OnPickedUpPreItemMove
/// — `sign` with any picture gives it to `item`'s new content.
#[crate::probe::hit]
pub fn on_picked_up_pre_item_move(world: &mut World, sign: Entity, item: &mut Item) {
    let painted = state::current(world, sign).filter(|s| texture_crcs(s).iter().any(|&crc| crc != 0));
    if let Some(s) = painted.filter(|_| associated::is_sign(world, item.itemid)) {
        on_sign_picked_up(world, sign, &s, item);
    }
}

/// port: ItemModSign.OnSignPickedUp
#[crate::probe::hit]
fn on_sign_picked_up(world: &mut World, sign: Entity, s: &Sign, item: &mut Item) {
    if let Some(content) = associated::create(world, item) {
        copy_info_from_sign(world, content, sign, s);
    }
}

/// port: SignContent.CopyInfoFromSign — no update of its own: the item's new owner sends the entity.
#[crate::probe::hit]
fn copy_info_from_sign(world: &mut World, content: Entity, sign: Entity, s: &Sign) {
    if let Some(mut r) = world.get_mut::<Restored>(content) {
        r.0.paintable_sign = Some(Box::new(PaintableSign { crcs: texture_crcs(s), edit_history: s.edit_history.clone() }));
    }
    file_storage::reassign_entity_id(world, sign, content);
}

/// port: Signage.OnDeployed — also PhotoFrame's and CarvablePumpkin's: the content of `planner`'s item goes to the new sign.
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, sign: Entity, planner: Entity) {
    let Some(item) = held_port::get_item(world, planner).filter(|i| associated::is_sign(world, i.itemid)) else { return };
    let content = associated::entity_of(world, item);
    if let Some(content) = content.filter(|_| state::class(world, sign).is_some()) {
        copy_info_to_sign(world, content, sign);
    }
}

/// port: SignContent.CopyInfoToSign
#[crate::probe::hit]
fn copy_info_to_sign(world: &mut World, content: Entity, sign: Entity) {
    let kept = world.get::<Restored>(content).and_then(|r| r.0.paintable_sign.as_deref().cloned()).unwrap_or_default();
    file_storage::reassign_entity_id(world, content, sign);
    state::edit(world, sign, |env, s| {
        signs::set_texture_crcs(env, s, &kept.crcs);
        s.edit_history = kept.edit_history;
    });
    ctx::update(world, sign);
}

/// port: SignContent.get_CrcToLoad — `None` when `e` is no SignContent.
#[crate::probe::hit]
pub fn crc_to_load(world: &World, e: Entity) -> Option<u32> {
    if !ctx::is(world, e, "SignContent") {
        return None;
    }
    let crcs = world.get::<Restored>(e).and_then(|r| r.0.paintable_sign.as_ref()?.crcs.first().copied());
    Some(crcs.unwrap_or(0))
}

/// port: SignContent.Save — the crcs alone: vanilla never writes the edit history, not even to disk.
#[crate::probe::hit]
pub fn save(_world: &World, _e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    msg.paintable_sign.get_or_insert_with(|| Box::new(PaintableSign { crcs: vec![0], ..Default::default() })).edit_history.clear();
}
