//! The contacts' mugshots: jpgs of the relationship manager, one per owner and contact, that clients fetch with `SV_RequestFile`.

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::Kind;
use rsf_net::NetReader;

use super::contacts::{Contacts, kind, manager};
use crate::deployable::signs::jpg::is_valid_jpg;
use crate::entity::file_storage;
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;

const MUGSHOT_MAX_FILE_SIZE: u32 = 65_536;

/// port: RelationshipManager.GetSteamIdHash
#[crate::probe::hit]
pub fn get_steam_id_hash(requester: u64, target: u64) -> u32 {
    (requester as u32) << 16 | u32::from(target as u16)
}

/// port: RelationshipManager.SERVER_ReceiveMugshot
#[crate::probe::hit]
pub(super) fn receive_mugshot(world: &mut World, player: Entity, read: &mut NetReader) -> Result<(), RpcError> {
    let owner = world.get::<Player>(player).map_or(0, |p| p.userid);
    let (other, client_crc) = (read.u64()?, read.u32()?);
    let mut contacts = world.resource_mut::<Contacts>();
    if !contacts.has_relations(owner, other) {
        return Ok(());
    }
    let relation = contacts.relation(owner, other, None);
    if relation.kind == kind::NONE || !relation.awaiting_mugshot {
        return Ok(());
    }
    relation.awaiting_mugshot = false;
    let old = relation.mugshot_crc;
    let Some(image) = read.game_bytes(MUGSHOT_MAX_FILE_SIZE)?.filter(|image| is_valid_jpg(image, 256, 512, false)) else {
        return Ok(());
    };
    let Some(manager) = manager(world) else { return Ok(()) };
    let part = get_steam_id_hash(owner, other);
    let crc = file_storage::store(world, manager, image, Kind::Jpg, part);
    if crc != client_crc {
        tracing::warn!("Client/Server FileStorage CRC differs");
    }
    if crc != old {
        file_storage::remove_exact(world, manager, old, Kind::Jpg, part);
    }
    let mut contacts = world.resource_mut::<Contacts>();
    contacts.relation(owner, other, None).mugshot_crc = crc;
    contacts.mark_dirty(player);
    Ok(())
}

/// port: PlayerRelationships.Forget
#[crate::probe::hit]
pub fn forget(world: &mut World, owner: u64, other: u64) -> bool {
    let Some(gone) = world.get_resource_mut::<Contacts>().and_then(|mut c| c.remove(owner, other)) else { return false };
    delete_mugshot(world, owner, other, gone.mugshot_crc);
    true
}

/// port: RelationshipManager.DeleteMugshot
#[crate::probe::hit]
fn delete_mugshot(world: &mut World, owner: u64, other: u64, crc: u32) {
    if crc == 0 {
        return;
    }
    if let Some(manager) = manager(world) {
        file_storage::remove_exact(world, manager, crc, Kind::Jpg, get_steam_id_hash(owner, other));
    }
}
