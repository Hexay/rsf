//! Connection lifecycle, research/08 §3: `Network.Connection` state, `ServerMgr` message
//! handlers, `ConnectionAuth`. One ECS entity per transport connection; the player entity is
//! separate (`entity::player`), linked by `ConnId`.

pub mod admin_entid;
pub mod admin_entity;
pub mod admin_spawn_item;
pub mod auth;
pub mod chat;
pub mod chat_history;
pub mod convar_engine_port;
pub mod convar_index;
pub mod chat_say;
pub mod cinematic;
pub mod clear_inventory;
pub mod cui;
pub mod connection_queue_port;
pub mod console;
pub mod convars;
pub mod dispatch;
pub mod flood;
pub mod give;
pub mod handshake;
pub mod housekeeping;
pub mod ready;
pub mod replicated;
pub mod server_mgr_port;
pub mod voice;
pub mod world_transfer;

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::entity::player;
use crate::net::{ConnId, Outbox, SendInfo};

/// `Network.Connection.State` (Facepunch.Network/Network/Connection.cs:12-20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnState {
    Unconnected,
    Connecting,
    InQueue,
    Welcoming,
    Connected,
    Disconnected,
}

/// What GiveUserInformation told us, sanitized as `ServerMgr.OnGiveUserInformation` does.
#[derive(Debug, Clone, Default)]
pub struct UserInfo {
    pub userid: u64,
    pub protocol: u32,
    pub os: String,
    pub username: String,
    pub branch: String,
    pub token: Vec<u8>,
    pub client_changeset: i32,
    pub client_build_time: i64,
    pub language: String,
}

/// `Network.Connection`.
#[derive(Component, Debug)]
pub struct Connection {
    pub id: ConnId,
    pub addr: SocketAddr,
    pub state: ConnState,
    /// Set by `JoinGame` once Approved is written.
    pub connected: bool,
    pub user: UserInfo,
    /// `ownerid`: the licence owner Steam reported (family sharing); 0 until then.
    pub owner_id: u64,
    /// `authStatusSteam`: "" while waiting, "ok", or the failure (`auth::routine`).
    pub auth_status_steam: String,
    /// When the transport connected (`GetSecondsConnected`).
    pub connected_at: Duration,
    pub auth_level: u32,
    pub encryption_level: u32,
    pub has_requested_world: bool,
    pub global_networking: bool,
    /// `connection.info`, from ClientReady.
    pub info: BTreeMap<String, String>,
    pub packet_rates: flood::PacketRates,
}

impl Connection {
    pub fn new(id: ConnId, addr: SocketAddr, connected_at: Duration) -> Self {
        Self {
            id,
            addr,
            state: ConnState::Unconnected,
            connected: false,
            user: UserInfo::default(),
            owner_id: 0,
            auth_status_steam: String::new(),
            connected_at,
            auth_level: 0,
            encryption_level: 0,
            has_requested_world: false,
            global_networking: false,
            info: BTreeMap::new(),
            packet_rates: Default::default(),
        }
    }

    /// `isAuthenticated`: every auth stage "ok". Only Auth_Steam runs here; EAC, central bans,
    /// Nexus and premium are vanilla's "ok" when disabled.
    pub fn is_authenticated(&self) -> bool {
        self.auth_status_steam == "ok"
    }
}

/// `Network.Server.connections` by id.
#[derive(Resource, Debug, Default)]
pub struct Connections(pub HashMap<ConnId, Entity>);

pub fn connection(world: &World, conn: ConnId) -> Option<&Connection> {
    let e = *world.resource::<Connections>().0.get(&conn)?;
    world.get::<Connection>(e)
}

pub fn connection_mut(world: &mut World, conn: ConnId) -> Option<Mut<'_, Connection>> {
    let e = *world.resource::<Connections>().0.get(&conn)?;
    world.get_mut::<Connection>(e)
}

/// port: Facepunch.Network.Raknet.Server.Kick — DisconnectReason (ReliableUnordered,
/// Immediate), close the transport, then the same cleanup as a disconnect.
#[crate::probe::hit]
pub fn kick(world: &mut World, conn: ConnId, reason: &str) {
    if connection(world, conn).is_none() {
        return;
    }
    tracing::info!("{conn:?} kicked: {reason}");
    let mut out = world.resource_mut::<Outbox>();
    out.send_payload(
        conn,
        &rsf_net::DisconnectReason(reason.to_owned()),
        SendInfo::IMMEDIATE_UNORDERED,
    );
    out.close(conn);
    on_disconnected(world, conn, &format!("Kicked: {reason}"));
}

/// port: BasePlayer.Kick — the connection's kick, then OnPlayerKicked on its player.
#[crate::probe::hit]
pub fn kick_player(world: &mut World, conn: ConnId, reason: &str) {
    let player = rsf_plugins::subscribed(rsf_plugins::Hook::OnPlayerKicked)
        .then(|| {
            world
                .query::<(Entity, &crate::entity::player::Player)>()
                .iter(world)
                .find_map(|(e, p)| (p.owner == Some(conn)).then_some(e))
        })
        .flatten();
    kick(world, conn, reason);
    if let Some(e) = player.filter(|&e| world.get_entity(e).is_ok()) {
        crate::plugins::server_hooks::player_kicked(world, e, reason);
    }
}

/// port: ServerMgr.OnDisconnected — leave auth (ending the
/// Steam session if it was ok), the player's `OnDisconnected`, forget the connection.
/// port: Network.Server.RemoveConnection
#[crate::probe::hit]
pub fn on_disconnected(world: &mut World, conn: ConnId, reason: &str) {
    let Some(&e) = world.resource::<Connections>().0.get(&conn) else {
        return;
    };
    tracing::info!("{conn:?} disconnected: {reason}");
    // Analytics.Azure.OnPlayerDisconnected's EventRecord guid: see determinism::det_ids
    crate::determinism::det_ids::next_guid(world);
    auth::routine::on_disconnect(world, conn);
    world.resource_mut::<Connections>().0.remove(&conn);
    match world.resource::<crate::entity::groups::SubscriberIndex>().0.get(&conn).copied() {
        Some(p) => crate::plugins::route::player_disconnected(world, p, |w| {
            crate::plugins::player_disconnected(w, p, reason);
            player::on_disconnected(w, conn);
        }),
        None => player::on_disconnected(world, conn),
    }
    world.despawn(e);
}
