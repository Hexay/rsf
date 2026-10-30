//! `ClanManager` with vanilla's local backend (`LocalClanBackend` / `LocalClan`, Rust.Clans.Local):
//! the clans in memory (`backend`), the manager's RPCs and their `Client_ReceiveActionResult`
//! replies (`rpc`), the change events (`changes`), name/MOTD/note checks (`validate`), the clan
//! file (`store`, vanilla's `clans.289.db`) and a replay's clan pins (`pins`).
//! See docs/server/TEAMS.md § Clans.

pub mod backend;
pub mod changes;
mod info;
pub mod pins;
mod roles;
mod rpc;
pub mod store;
pub mod validate;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

pub use backend::{Clan, Clans};
use crate::entity::Networkable;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;

/// `StringPool.Get("assets/bundled/prefabs/system/server/clan_manager.prefab")`.
pub const CLAN_MANAGER_PREFAB: u32 = 1_817_273_498;

/// `ClanResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ClanResult {
    Fail = 0,
    Success = 1,
    NoClan = 3,
    NotFound = 4,
    NoPermission = 5,
    InvalidTextEmpty = 6,
    InvalidTextTooShort = 7,
    InvalidTextTooLong = 8,
    InvalidTextInvalidCharacters = 9,
    InvalidLogo = 11,
    InvalidColor = 12,
    DuplicateName = 13,
    RoleNotEmpty = 14,
    CannotSwapLeader = 15,
    CannotDeleteLeader = 16,
    CannotKickLeader = 17,
    CannotDemoteLeader = 18,
    AlreadyInAClan = 19,
    CantModifyClanHere = 20,
    ClanIsFull = 21,
}

fn convar<'a>(world: &'a World, name: &str) -> Option<&'a str> {
    world.get_resource::<crate::conn::convars::ConsoleVars>()?.get(name)
}

/// `clan.enabled`.
pub fn enabled(world: &World) -> bool {
    convar(world, "clan.enabled").is_none_or(|v| v == "True")
}

/// `clan.maxmembercount`.
pub fn max_member_count(world: &World) -> i32 {
    convar(world, "clan.maxmembercount").and_then(|v| v.parse().ok()).unwrap_or(100).max(0)
}

/// `BasePlayer.clanId`: the user's clan, 0 for none.
pub fn clan_id_of(world: &World, userid: u64) -> i64 {
    world.get_resource::<Clans>().and_then(|c| c.clan_of(userid)).unwrap_or(0)
}

/// port: BasePlayer.CanModifyClan — always when `clan.editsrequireclantable` is off; else the
/// player must stand in a clan table's `TriggerClanModify`.
// TODO: the clan table trigger volumes (no truth data yet); nobody stands in one.
pub fn can_modify_clan(world: &World) -> bool {
    convar(world, "clan.editsrequireclantable").is_some_and(|v| v == "False")
}

/// port: Chat.sayAs's clan channel → LocalClan.SendChatMessage — a member's valid line, sent
/// to the clan's online members by the next `HandleEvents`.
pub fn send_chat(world: &mut World, userid: u64, name: &str, message: &str) -> bool {
    ensure(world);
    let id = clan_id_of(world, userid);
    let Ok(text) = validate::chat_message(message) else { return false };
    if id == 0 {
        return false;
    }
    let event = changes::Event::Chat { clan: id, steam_id: userid, name: name.to_owned(), message: text };
    world.resource_mut::<Clans>().events.push(event);
    true
}

/// `ClanUtility.Timestamp`: unix milliseconds now.
pub fn timestamp(world: &World) -> i64 {
    let epoch0 = world.get_resource::<crate::persist::Persist>().map_or(0.0, |p| p.epoch0);
    let now = f64::from(world.resource::<crate::sim::SimTime>().seconds());
    ((epoch0 + now) * 1000.0) as i64
}

fn is_manager(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == CLAN_MANAGER_PREFAB)
}

/// The ClanManager entity (restored from the save; vanilla spawns it with the server).
pub fn manager(world: &mut World) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Networkable)>();
    q.iter(world).find(|(_, n)| n.prefab_id == CLAN_MANAGER_PREFAB).map(|(e, _)| e)
}

/// RPCs on the ClanManager; `false` when the target is not it or the RPC not one of its own.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if !is_manager(world, target) {
        return Ok(false);
    }
    rpc::on_rpc(world, player, target, msg)
}

/// port: ClanManager.Save — `backendType` for disk only.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if !is_manager(world, e) {
        return;
    }
    msg.clan_manager = info.for_disk.then(|| {
        Box::new(rsf_proto::generated::protobuf::ClanManager { backend_type: Some("local".into()) })
    });
}

/// port: ClanManager.Initialize — the backend opened on first use: the clan file, then a
/// replay's pins.
pub(crate) fn ensure(world: &mut World) {
    if world.contains_resource::<Clans>() {
        return;
    }
    let mut c = store::load(world);
    pins::apply(world, &mut c);
    world.insert_resource(c);
}

/// Each frame: the change tracker's `HandleEvents` invoke when due, then the clan file.
pub fn frame(world: &mut World) {
    ensure(world);
    changes::frame(world);
    store::write_if_changed(world);
}
