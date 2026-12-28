//! The Inbound schedule's first system: every delivered event, in arrival order.

use bevy_ecs::prelude::*;
use rsf_net::{DisconnectReason, MessageType, NetReader, Payload, packet_type};

use super::{connection, flood, handshake, kick, on_disconnected, ready, world_transfer};
use crate::config::ServerConfig;
use crate::entity::tick::on_player_tick;
use crate::net::{ConnId, Inbox, NetEvent};
use crate::rpc_router::on_rpc_message;

/// Drains the inbox serially, like vanilla's single network-read callback: one connection's
/// packets keep their order across message types.
pub fn on_network_message(world: &mut World) {
    let events = std::mem::take(&mut world.resource_mut::<Inbox>().0);
    for ev in events {
        match ev {
            NetEvent::Connected { conn, addr } => handshake::on_new_connection(world, conn, addr),
            NetEvent::Message { conn, data } => {
                let since = world.increment_change_tick();
                route(world, conn, &data);
                crate::entity::holster::watch_touched(world, since);
                crate::missions::acquire::on_items_added(world);
            }
            NetEvent::Disconnected { conn, reason } => on_disconnected(world, conn, &reason),
        }
        crate::plugins::after_message(world);
    }
}

/// port: ServerMgr.OnNetworkMessage — messages that need `connected` are dropped before the flood
/// gate (`flood`); a handled message counts after its handler, except World, whose arm breaks first.
#[crate::probe::hit]
fn route(world: &mut World, conn: ConnId, data: &[u8]) {
    let Some(c) = connection(world, conn) else {
        // A packet from an unknown connection is dropped (Raknet/Server.cs:208).
        return;
    };
    let connected = c.connected;
    let Ok(t) = packet_type(data) else {
        return kick(world, conn, "Sent Unhandled Message");
    };
    let handled = match t {
        MessageType::GiveUserInformation => true,
        MessageType::World => connected && world.resource::<ServerConfig>().level_transfer,
        MessageType::Ready
        | MessageType::Tick
        | MessageType::RPCMessage
        | MessageType::ConsoleCommand
        | MessageType::DisconnectReason
        | MessageType::VoiceData => connected,
        _ => false,
    };
    if let Some(reason) = handled.then(|| flood::flooding(world, conn, t)).flatten() {
        return kick(world, conn, reason);
    }
    handle(world, conn, t, connected, data);
    if handled && t != MessageType::World {
        flood::count(world, conn, t);
    }
}

fn handle(world: &mut World, conn: ConnId, t: MessageType, connected: bool, data: &[u8]) {
    match t {
        MessageType::GiveUserInformation => handshake::on_give_user_information(world, conn, data),
        MessageType::Ready if connected => ready::client_ready(world, conn, data),
        MessageType::Tick if connected => {
            if on_player_tick(world, conn, data).is_err() {
                kick(world, conn, "Invalid Packet: Player Tick");
            }
        }
        // WorldNetworking.OnServerMessageReceived reads one Int32; whatever follows is ignored.
        MessageType::World if connected && world.resource::<ServerConfig>().level_transfer => {
            match NetReader::packet(data, MessageType::World).and_then(|mut r| r.i32()) {
                Ok(request) => world_transfer::on_server_message_received(world, conn, request),
                Err(_) => kick(world, conn, "Invalid Packet: World"),
            }
        }
        MessageType::DisconnectReason if connected => match DisconnectReason::decode(data) {
            Ok(r) => {
                handshake::read_disconnect_reason(world, conn, &r.0);
                world.resource_mut::<crate::net::Outbox>().close(conn);
                on_disconnected(world, conn, "Disconnected");
            }
            Err(_) => kick(world, conn, "Invalid Packet: Disconnect Reason"),
        },
        MessageType::RPCMessage if connected => {
            if let Some(reason) = on_rpc_message(world, conn, data) {
                kick(world, conn, &reason);
            }
        }
        MessageType::ConsoleCommand if connected => {
            super::console::on_client_command(world, conn, data)
        }
        MessageType::VoiceData if connected => super::voice::on_player_voice(world, conn, data),
        // EAC is never exchanged on an insecure server.
        MessageType::ConsoleCommand | MessageType::VoiceData | MessageType::EAC => {}
        MessageType::Ready
        | MessageType::Tick
        | MessageType::World
        | MessageType::RPCMessage
        | MessageType::DisconnectReason => {}
        _ => kick(world, conn, "Sent Unhandled Message"),
    }
}
