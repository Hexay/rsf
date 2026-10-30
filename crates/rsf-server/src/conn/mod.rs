//! Connection lifecycle, research/08 §3: `Network.Connection` state, `ServerMgr` message
//! handlers, `ConnectionAuth`. One ECS entity per transport connection; the player entity is
//! separate (`entity::player`), linked by `ConnId`.

pub mod admin_entity;
pub mod auth;
pub mod chat;
pub mod chat_say;
pub mod console;
pub mod convars;
pub mod dispatch;
pub mod give;
pub mod handshake;
pub mod housekeeping;
pub mod ready;
pub mod replicated;
pub mod world_transfer;

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;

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
    /// `ownerid`: the Steam account that owns the game (a family-share lender); 0 = unknown.
    pub owner_id: u64,
    pub auth_level: u32,
    pub encryption_level: u32,
    pub has_requested_world: bool,
    pub global_networking: bool,
    /// `connection.info`, from ClientReady.
    pub info: BTreeMap<String, String>,
    /// Sim seconds at transport connect (`GetSecondsConnected`).
    pub connected_at: f32,
}

impl Connection {
    pub fn new(id: ConnId, addr: SocketAddr) -> Self {
        Self {
            id,
            addr,
            state: ConnState::Unconnected,
            connected: false,
            user: UserInfo::default(),
            owner_id: 0,
            connected_at: 0.0,
            auth_level: 0,
            encryption_level: 0,
            has_requested_world: false,
            global_networking: false,
            info: BTreeMap::new(),
        }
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

/// port: ServerMgr.OnDisconnected (+ Network.Server.RemoveConnection) — cancel auth, the
/// player's `OnDisconnected`, forget the connection.
pub fn on_disconnected(world: &mut World, conn: ConnId, reason: &str) {
    let Some(e) = world.resource_mut::<Connections>().0.remove(&conn) else {
        return;
    };
    tracing::info!("{conn:?} disconnected: {reason}");
    world.resource_mut::<auth::AuthProvider>().0.cancel(conn);
    player::on_disconnected(world, conn);
    world.despawn(e);
}
