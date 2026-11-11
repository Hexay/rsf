//! The World request: the map's prefab and path lists, streamed when `levelTransfer` is on.

use bevy_ecs::prelude::*;
use rsf_net::WorldData;
use rsf_proto::generated::protobuf::{WorldMessage, WorldMessageMessageType};

use super::connection_mut;
use crate::net::{ConnId, Outbox, SendInfo};
use crate::world::WorldInfo;

const PREFABS_PER_PACKET: usize = 100;
const PATHS_PER_PACKET: usize = 10;

/// port: WorldNetworking.OnServerMessageReceived
#[crate::probe::hit]
pub fn on_server_message_received(world: &mut World, conn: ConnId, request: i32) {
    if request == rsf_net::WorldRequest::REQUEST {
        send_world_data(world, conn);
    }
}

/// port: WorldNetworking.SendWorldData(Connection) —once per connection. Prefabs fill packets of 100, then
/// paths of 10 continue in the same message; the last one is Done.
#[crate::probe::hit]
pub fn send_world_data(world: &mut World, conn: ConnId) {
    let Some(mut c) = connection_mut(world, conn) else {
        return;
    };
    if c.has_requested_world {
        tracing::warn!("{conn:?} requested world data more than once");
        return;
    }
    c.has_requested_world = true;
    let messages = world_messages(world.resource::<WorldInfo>());
    tracing::info!(
        "{conn:?} join: World requested — {} packets",
        messages.len()
    );
    let mut out = world.resource_mut::<Outbox>();
    for m in messages {
        out.send_payload(conn, &WorldData(m), SendInfo::RELIABLE);
    }
}

pub fn world_messages(w: &WorldInfo) -> Vec<WorldMessage> {
    let mut out = Vec::new();
    let mut data = WorldMessage::default();
    for p in &w.prefabs {
        if data.prefabs.len() >= PREFABS_PER_PACKET {
            data.status = WorldMessageMessageType::Receive;
            out.push(std::mem::take(&mut data));
        }
        data.prefabs.push(p.clone());
    }
    for p in &w.paths {
        if data.paths.len() >= PATHS_PER_PACKET {
            data.status = WorldMessageMessageType::Receive;
            out.push(std::mem::take(&mut data));
        }
        data.paths.push(p.clone());
    }
    data.status = WorldMessageMessageType::Done;
    out.push(data);
    out
}
