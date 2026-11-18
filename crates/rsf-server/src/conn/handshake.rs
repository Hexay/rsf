//! From transport connect to `Approved`: research/08 §3 steps 1–5.

use std::net::SocketAddr;

use bevy_ecs::prelude::*;
use rsf_net::{
    Approved, GiveUserInformation, NetError, PROTOCOL, Payload, RequestUserInformation, sanitize,
};
use rsf_proto::generated::protobuf::Approval;

use super::auth::routine;
use super::{ConnState, Connection, Connections, UserInfo, connection, connection_mut, kick};
use crate::config::ServerConfig;
use crate::console::text::format_seconds_long;
use crate::net::{ConnId, Outbox, SendInfo};
use crate::users::{ServerUsers, UserGroup};
use crate::world::WorldInfo;

/// port: Network.Server.OnNewConnection(Connection) —per-IP limit, then RequestUserInformation.
#[crate::probe::hit]
pub fn on_new_connection(world: &mut World, conn: ConnId, addr: SocketAddr) {
    let now = world.resource::<crate::sim::SimTime>().now;
    let e = world.spawn(Connection::new(conn, addr, now)).id();
    world.resource_mut::<Connections>().0.insert(conn, e);
    let same_ip = world
        .query::<&Connection>()
        .iter(world)
        .filter(|c| c.addr.ip() == addr.ip())
        .count();
    tracing::info!("{conn:?} join: transport connected from {addr} — RequestUserInformation");
    if same_ip > world.resource::<ServerConfig>().max_connections_per_ip {
        kick(world, conn, "Too many connections from this IP");
        return;
    }
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &RequestUserInformation, SendInfo::RELIABLE);
}

/// port: ServerMgr.OnGiveUserInformation — `raw` is the undecoded packet: the state check comes
/// before any read, and a read failure is "Invalid Packet: User Information" as vanilla's catch.
#[crate::probe::hit]
pub fn on_give_user_information(world: &mut World, conn: ConnId, raw: &[u8]) {
    let Some(c) = connection(world, conn) else {
        return;
    };
    if c.state != ConnState::Unconnected {
        return kick(world, conn, "Invalid connection state");
    }
    if let Some(mut c) = connection_mut(world, conn) {
        c.state = ConnState::Connecting;
    }
    // An empty OS throws in vanilla, so it surfaces as the generic invalid-packet kick.
    let info = match GiveUserInformation::decode(raw) {
        Ok(info) => info,
        Err(NetError::Rejected(r)) if r != "Invalid OS" => return kick(world, conn, r),
        Err(_) => return kick(world, conn, "Invalid Packet: User Information"),
    };
    let user = UserInfo {
        userid: info.userid,
        protocol: info.protocol,
        os: sanitize(&info.os, 128, false),
        username: sanitize(&info.username, 256, false).trim().to_owned(),
        branch: sanitize(&info.branch, 128, false),
        token: info.token,
        client_changeset: info.client_changeset,
        client_build_time: info.client_build_time,
        language: sanitize(&info.language, 256, false),
    };
    tracing::info!(
        "{conn:?} join: GiveUserInformation — {:?} steamid {} protocol {} os {:?} changeset {}",
        user.username,
        user.userid,
        user.protocol,
        user.os,
        user.client_changeset
    );
    let protocol = user.protocol;
    if let Some(mut c) = connection_mut(world, conn) {
        c.user = user;
    }
    crate::plugins::client_auth(world, conn);
    // Server branch is empty (BuildInfo.Scm.Branch of a local build): every client branch passes.
    if protocol > PROTOCOL {
        return kick(
            world,
            conn,
            "Wrong Connection Protocol: Server update required!",
        );
    }
    if protocol < PROTOCOL {
        return kick(
            world,
            conn,
            "Wrong Connection Protocol: Client update required!",
        );
    }
    connection_auth_on_new_connection(world, conn);
}

/// port: ConnectionAuth.OnNewConnection — the synchronous checks, then `AuthorisationRoutine`
/// (`auth::routine`).
#[crate::probe::hit]
pub fn connection_auth_on_new_connection(world: &mut World, conn: ConnId) {
    let Some(mut c) = connection_mut(world, conn) else {
        return;
    };
    c.connected = false;
    let user = c.user.clone();
    if user.token.len() < 32 {
        return reject(world, conn, "Invalid Token");
    }
    if user.userid == 0 {
        return reject(world, conn, "Invalid SteamID");
    }
    if user.protocol != PROTOCOL {
        return reject(world, conn, "Incompatible Version");
    }
    if let Some(reason) = ban_reason(world, user.userid) {
        return reject(world, conn, &reason);
    }
    let level = match crate::users::group_of(world, user.userid) {
        UserGroup::Owner => 2,
        UserGroup::Moderator => 1,
        _ => 0,
    };
    // TODO: DeveloperList (manifest Administrators) is auth level 3.
    if let Some(mut c) = connection_mut(world, conn) {
        c.auth_level = level;
    }
    if let Some(reason) = crate::plugins::user_approve(world, conn) {
        if !reason.is_empty() {
            reject(world, conn, &reason);
        }
        return;
    }
    routine::begin(world, conn);
}

/// The `ServerUsers` ban rejection: "You are banned from this server[ for <left>] (<notes>)".
fn ban_reason(world: &mut World, userid: u64) -> Option<String> {
    let now = crate::users::now(world);
    let mut users = world.get_resource_mut::<ServerUsers>()?;
    let ban = users.get(userid, now).filter(|u| u.group == UserGroup::Banned)?;
    let left = if ban.expiry > 0 { format!(" for {}", format_seconds_long(ban.expiry - now)) } else { String::new() };
    Some(format!("You are banned from this server{left} ({})", ban.notes))
}

/// port: ConnectionAuth.Reject
#[crate::probe::hit]
pub fn reject(world: &mut World, conn: ConnId, reason: &str) {
    reject_private(world, conn, reason, None);
}

/// port: ConnectionAuth.Reject — `private` is logged instead of the reason the client gets.
#[crate::probe::hit]
pub fn reject_private(world: &mut World, conn: ConnId, reason: &str, private: Option<&str>) {
    tracing::info!("{conn:?} Rejecting connection - {}", private.unwrap_or(reason));
    kick(world, conn, reason);
}

/// port: ConnectionAuth.Approve — after the post-auth checks, `ConnectionQueue.Join`; M1 has no
/// queue or slot limit, so it is `JoinGame` at once (TODO queue).
#[crate::probe::hit]
pub fn approve(world: &mut World, conn: ConnId) {
    let Some(userid) = connection(world, conn).map(|c| c.user.userid) else {
        return;
    };
    let already = world.query::<&Connection>().iter(world).any(|c| {
        c.id != conn
            && c.user.userid == userid
            && matches!(c.state, ConnState::Welcoming | ConnState::Connected)
    });
    if already {
        return reject(world, conn, "You are already connected as a player!");
    }
    if let Some(mut c) = connection_mut(world, conn) {
        c.state = ConnState::Welcoming;
    }
    join_game(world, conn);
}

/// port: ServerMgr.JoinGame — Approved, then `connected`. Encryption is always 0: no EAC.
#[crate::probe::hit]
pub fn join_game(world: &mut World, conn: ConnId) {
    let approval = approval(
        world.resource::<ServerConfig>(),
        world.resource::<WorldInfo>(),
    );
    tracing::info!(
        "{conn:?} join: auth ok — Approved sent (level {:?}, seed {}, size {}, checksum {}, transfer {})",
        approval.level.as_deref().unwrap_or(""),
        approval.level_seed,
        approval.level_size,
        approval.checksum.as_deref().unwrap_or(""),
        approval.level_transfer
    );
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &Approved(approval), SendInfo::RELIABLE);
    if let Some(mut c) = connection_mut(world, conn) {
        c.encryption_level = 0;
        c.connected = true;
    }
}

/// The `Approval` fields `JoinGame` sets (ServerMgr.cs:2037-2072), from config and the loaded
/// map. Unset strings are still on the wire as "" (pooled protos reset them, Approval.cs:71-93):
/// `levelConfig` is `World.Config.JsonString`, empty without a world config. `version` keeps
/// vanilla's `<branch>#<changeset>` shape. No Nexus: `nexus` false, `nexusId` 0.
pub fn approval(cfg: &ServerConfig, w: &WorldInfo) -> Approval {
    Approval {
        level: Some(cfg.level.clone()),
        hostname: Some(cfg.hostname.clone()),
        official: false,
        level_seed: w.seed,
        level_size: w.size,
        checksum: Some(w.checksum.clone()),
        encryption: 0,
        level_url: Some(cfg.level_url.clone()),
        level_transfer: cfg.level_transfer,
        version: Some(format!("rsf#{}", env!("CARGO_PKG_VERSION"))),
        level_config: Some(String::new()),
        nexus_endpoint: Some(cfg.nexus_endpoint.clone()),
        dns_endpoint: Some(cfg.favorites_endpoint.clone()),
        ..Default::default()
    }
}

/// port: ServerMgr.ReadDisconnectReason
#[crate::probe::hit]
pub fn read_disconnect_reason(world: &World, conn: ConnId, reason: &str) {
    if !reason.is_empty() && connection(world, conn).is_some() {
        tracing::info!("{conn:?} disconnecting: {}", sanitize(reason, 4096, false));
    }
}
