//! The Inbound schedule's first system: every delivered event, in arrival order.

use bevy_ecs::prelude::*;
use rsf_net::{DisconnectReason, MessageType, NetReader, Payload, Ready, packet_type};

use super::{connection, handshake, kick, on_disconnected, ready, world_transfer};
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
            NetEvent::Message { conn, data } => route(world, conn, &data),
            NetEvent::Disconnected { conn, reason } => on_disconnected(world, conn, &reason),
        }
        crate::plugins::after_message(world);
    }
}

/// port: ServerMgr.OnNetworkMessage — no per-type flood limits yet (TODO
/// `maxpacketspersecond_*`). Messages that need `connected` are dropped before it.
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
    match t {
        MessageType::GiveUserInformation => handshake::on_give_user_information(world, conn, data),
        MessageType::Ready if connected => match Ready::decode(data) {
            Ok(r) => ready::client_ready(world, conn, r.0),
            Err(_) => kick(world, conn, "Invalid Packet: Client Ready"),
        },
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
