//! The secrets a loaded record holds (`Restored` is the disk's form) that vanilla's `Save` writes for the disk or for
//! an entitled viewer only: taken out of a network message before our own writers run.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::flags_port::is_locked;
use super::msg_pool::{pooled_boat_code, pooled_wheel_code};
use super::save::SaveInfo;
use super::{NetId, NetIndex};
use crate::base::{lock, slots};
use crate::deployable::ctx::is;
use crate::deployable::rentable::{self, break_in::is_intruder};
use crate::deployable::small::displaying_box_port::{DisplayingBox, ShowCheck, can_show_to_player};
use crate::privilege::cupboard::Privilege;
use crate::teams::Teams;

/// Leaves in `msg` what `info.for_connection` may see of the record.
pub fn clear(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.container_corpse = None;
    msg.static_respawn = None;
    msg.whitelist = None;
    msg.smart_alarm = None;
    msg.key_lock = None;
    msg.command_block = None;
    msg.vending_machine_stats = None;
    msg.reclaim_manager = None;
    msg.industrial_crafter = None;
    msg.computer_station = None;
    msg.mounted_weapon = None;
    if let Some(m) = msg.lootable_corpse.as_mut() {
        m.private_data = None;
    }
    if let Some(wear) = msg.base_player.as_mut().and_then(|p| p.inventory.as_mut()?.inv_wear.as_mut()) {
        for item in &mut wear.contents {
            item.contents = None;
        }
    }
    if let Some(m) = msg.steering_wheel.as_mut() {
        m.lock_code = pooled_wheel_code(world);
    }
    if let Some(m) = msg.player_boat.as_mut() {
        m.lock_code = pooled_boat_code(world);
    }
    if let Some(m) = msg.explosive.as_mut() {
        m.freq = 0;
    }
    if let Some(m) = msg.io_entity.as_mut()
        && (is(world, e, "RFBroadcaster") || is(world, e, "RFReceiver"))
    {
        m.generic_int1 = 0;
    }
    if let Some(m) = crate::notify::contacts_save::record(msg) {
        m.team_list.clear();
        m.relationships.clear();
    }
    viewer_fields(world, e, info, msg);
}

fn viewer_fields(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let viewer = world.resource::<super::groups::SubscriberIndex>().0.get(&info.for_connection).copied();
    let user = viewer.map_or(0, |v| lock::user(world, v));
    if let Some(m) = msg.rentable_shop.as_mut() {
        m.has_stored_items = m.stored_item_ids.contains(&user);
        m.stored_item_ids.clear();
        m.stored_items.clear();
        m.stored_item_timestamp.clear();
    }
    if let Some(m) = msg.apartment_room.as_mut()
        && !can_enter_apartment(world, &m.owners, user)
    {
        m.owners.clear();
    }
    if let Some(m) = msg.displaying_box_storage.as_mut()
        && !viewer.is_some_and(|v| box_shows_to(world, e, NetId(m.privelege_entity_id.0), v))
    {
        m.privelege_entity_id = NetworkableId(0);
    }
    if msg.deep_sea_manager.is_some() {
        crate::deep_sea_sync::save(world, e, info, viewer.map(|_| user), msg);
    }
}

/// `ApartmentRoom.IsAuthed(user, EnterApartment)`: an owner or an owner's team mate.
// TODO(exact): `apartment.adminapartmentbypass` (default false).
fn can_enter_apartment(world: &World, owners: &[u64], user: u64) -> bool {
    let teams = world.get_resource::<Teams>();
    let team = teams.and_then(|t| t.find(t.players_team(user)?));
    owners.contains(&user) || team.is_some_and(|t| owners.iter().any(|o| t.members.contains(o)))
}

/// Whether the viewer's message of a loaded room or a shop is its own, never the shared cache's
/// (`ApartmentRoom`'s and `RentableShop`'s `CanUseNetworkCache`).
pub(super) fn own_message(world: &World, e: Entity, viewer: Entity) -> bool {
    if let Some(shop) = world.get::<rentable::RentableShop>(e) {
        let user = lock::user(world, viewer);
        return shop.saved.get(&user).is_some() || is_intruder(world, e, user);
    }
    let Some(super::saved::Restored(r)) = world.get::<super::saved::Restored>(e) else { return false };
    let user = lock::user(world, viewer);
    r.apartment_room.as_ref().is_some_and(|m| can_enter_apartment(world, &m.owners, user))
        || r.rentable_shop.as_ref().is_some_and(|m| m.stored_item_ids.contains(&user))
}

/// `DisplayingBoxStorage.CanShowToPlayer`, `privilege` being its `cachedPrivilege`.
// TODO(exact): `openAccessPlayers` (none here).
fn box_shows_to(world: &World, e: Entity, privilege: NetId, viewer: Entity) -> bool {
    let player = lock::user(world, viewer);
    let check = ShowCheck {
        lock: slots::get_lock(world, e).map(|l| (is_locked(world, l), lock::opens_locked(world, l, viewer))),
        privilege: world.resource::<NetIndex>().0.get(&privilege).map(|&p| world.get::<Privilege>(p).map(|p| p.is_authed(player))),
        player,
    };
    can_show_to_player(&DisplayingBox::default(), check)
}
