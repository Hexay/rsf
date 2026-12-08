//! `ServerMgr.OnNetworkMessage`'s per-type flood gate over `Network.Connection.packetsPerSecond`.

use bevy_ecs::prelude::*;
use rsf_net::MessageType;

use super::connection_mut;
use crate::entity::time_average::TimeAverage;
use crate::net::ConnId;

/// `Connection.packetsPerSecond`: one rate per `Message.Type` index.
pub type PacketRates = [TimeAverage; 29];

/// `server.maxpacketspersecond_rpc`.
const MAX_RPC: u64 = 200;
/// `server.maxpacketspersecond_command`.
const MAX_COMMAND: u64 = 100;
/// `server.maxpacketspersecond_tick`.
const MAX_TICK: u64 = 300;
/// `server.maxpacketspersecond_world`.
const MAX_WORLD: u64 = 1;
/// `server.maxpacketspersecond_voice`.
const MAX_VOICE: u64 = 100;

fn gate(t: MessageType) -> Option<(u64, &'static str)> {
    Some(match t {
        MessageType::GiveUserInformation => (1, "Packet Flooding: User Information"),
        MessageType::Ready => (1, "Packet Flooding: Client Ready"),
        MessageType::RPCMessage => (MAX_RPC, "Packet Flooding: RPC Message"),
        MessageType::ConsoleCommand => (MAX_COMMAND, "Packet Flooding: Client Command"),
        MessageType::DisconnectReason => (1, "Packet Flooding: Disconnect Reason"),
        MessageType::Tick => (MAX_TICK, "Packet Flooding: Player Tick"),
        MessageType::World => (MAX_WORLD, "Packet Flooding: World"),
        // Vanilla's voice gate reuses the Disconnect Reason text.
        MessageType::VoiceData => (MAX_VOICE, "Packet Flooding: Disconnect Reason"),
        _ => return None,
    })
}

/// port: Network.Connection.GetPacketsPerSecond(Type) against `t`'s limit — the kick reason when
/// `conn` is flooding `t`. Gotcha: vanilla's clock is `TimeEx.realtimeSinceStartup`, a stopwatch
/// read at the packet; ours is the frame's realtime.
#[crate::probe::hit]
pub fn flooding(world: &mut World, conn: ConnId, t: MessageType) -> Option<&'static str> {
    let (limit, reason) = gate(t)?;
    let now = crate::autoturret::realtime(world);
    let mut c = connection_mut(world, conn)?;
    let rate = c.packet_rates.get_mut(t as usize)?;
    (rate.calculate(now) >= limit).then_some(reason)
}

/// port: Network.Connection.AddPacketsPerSecond(Type)
#[crate::probe::hit]
pub fn count(world: &mut World, conn: ConnId, t: MessageType) {
    if let Some(rate) = connection_mut(world, conn).as_mut().and_then(|c| c.packet_rates.get_mut(t as usize)) {
        rate.increment();
    }
}
