//! Client→server RPCs: ServerMgr.OnRPCMessage → BaseEntity.SV_RPCMessage → the `[RPC_Server]`
//! handlers. Ids are `StringPool` hashes (out/truth/25675327/stringpool.json `byName`). The
//! table of what each RPC seen from a real client does is in docs/server/SERVER.md.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, Payload, RpcMessage};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::MapNoteList;

use super::groups::SubscriberIndex;
use super::loading::send_respawn_options;
use super::player::Player;
use super::rpc_inventory;
use super::trees::{self, TreeManager};
use super::{NetId, NetIndex, Networkable, rpc};
use crate::net::{ConnId, Outbox};
use crate::sim::SimTime;

pub mod ids {
    pub const REQUEST_RESPAWN_INFORMATION: u32 = 52_352_806;
    pub const SERVER_REQUEST_MARKERS: u32 = 2_567_683_804;
    pub const CLIENT_LOADING_COMPLETE: u32 = 3_782_818_894;
    pub const CLIENT_KEEP_CONNECTION_ALIVE: u32 = 935_768_323;
    pub const ON_PLAYER_LANDED: u32 = 1_998_170_713;
    pub const REQUEST_SERVER_EMOJI: u32 = 1_774_681_338;
}

/// Seen from real clients, decoded by name only and ignored in M1 (no items, held entities,
/// deployables, trees, missions or Steam inventory); logged once each.
const IGNORED: &[(u32, &str)] = &[
    (
        643_458_331,
        "UpdateSteamInventory (SteamInventory: skin ownership, no reply)",
    ),
    (
        3_637_080_058,
        "Server_RequestValidMissionsUpdate (no mission providers)",
    ),
    (
        1_552_640_099,
        "BroadcastSignalFromClient (held entity signal)",
    ),
    (4_088_326_849, "PlayerAttack (melee hit)"),
    (1_872_774_636, "DoPlace (planner/deployable)"),
    (2_778_075_470, "Pickup (world item)"),
    (
        232_075_937,
        "RPC_RequestQualityUpdate (GrowableEntity quality)",
    ),
    (3_010_584_743, "Ignite (campfire/torch)"),
];

/// RPC ids already noted in the log.
#[derive(Resource, Debug, Default)]
pub struct RpcNotes(HashSet<u32>);

/// port: Network.TimeAverageValueData — a per-second rate that blends the previous second in.
#[derive(Debug, Clone, Copy, Default)]
struct TimeAverage {
    refresh: f64,
    prev: u64,
    next: u64,
}

impl TimeAverage {
    fn calculate(&mut self, now: f64) -> u64 {
        let mut dt = now - self.refresh;
        if dt >= 1.0 {
            self.prev = (self.next as f64 / dt + 0.5) as u64;
            self.next = 0;
            self.refresh = now;
            dt = 0.0;
        }
        (self.prev as f64 * (1.0 - dt)) as u64 + self.next
    }
}

/// `BasePlayer.rpcHistory`.
#[derive(Component, Debug, Default)]
pub struct RpcHistory(HashMap<u32, TimeAverage>);

/// Why an RPC kicks: a bad message ("Invalid Packet: RPC Message"), or a handler that threw on
/// its arguments (the generated `OnRpcMessage`'s "RPC Error in <name>").
#[derive(Debug)]
pub enum RpcError {
    Invalid,
    InHandler(&'static str),
}

impl From<rsf_net::NetError> for RpcError {
    fn from(_: rsf_net::NetError) -> Self {
        Self::Invalid
    }
}

/// port: ServerMgr.OnRPCMessage — an unknown target or a connection without a player is
/// dropped; failures are the caller's kick.
pub fn on_rpc_message(world: &mut World, conn: ConnId, data: &[u8]) -> Result<(), RpcError> {
    let msg = RpcMessage::decode(data)?;
    let Some(&target) = world.resource::<NetIndex>().0.get(&NetId(msg.entity)) else {
        return Ok(());
    };
    let Some(&player) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return Ok(());
    };
    if target == player && on_player_rpc(world, player, &msg)? {
        return Ok(());
    }
    if target != player && on_entity_rpc(world, player, target, &msg) {
        return Ok(());
    }
    note_once(world, msg.name_id);
    Ok(())
}

/// The `OnRpcMessage` of entities other than the sender's player. `false` when unhandled.
fn on_entity_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> bool {
    let target_id = world.get::<Networkable>(target).map(|n| n.id);
    let tree_manager = world.get_resource::<TreeManager>().and_then(|t| t.entity);
    match msg.name_id {
        // port: TreeManager.SERVER_RequestTrees — CallsPerSecond(0): only a player's first.
        trees::SERVER_REQUEST_TREES if target_id.is_some() && target_id == tree_manager => {
            if calls_per_second(world, player, msg.name_id, 0) {
                trees::start_trees_batch(world, player);
            }
            true
        }
        _ => false,
    }
}

/// port: BasePlayer.OnRpcMessage — the handlers a join needs, each `FromOwner` (the target is
/// the sender's player). `false` when M1 has no handler.
fn on_player_rpc(world: &mut World, e: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    match msg.name_id {
        rpc_inventory::MOVE_ITEM => rpc_inventory::move_item(world, e, &msg.args)
            .map_err(|_| RpcError::InHandler("MoveItem"))?,
        rpc_inventory::ITEM_CMD => rpc_inventory::item_cmd(world, e, &msg.args)
            .map_err(|_| RpcError::InHandler("ItemCmd"))?,
        rpc_inventory::SWAP_HOTBAR => rpc_inventory::swap_hotbar(world, e),
        ids::REQUEST_RESPAWN_INFORMATION => {
            if calls_per_second(world, e, msg.name_id, 1) {
                send_respawn_options(world, e);
            }
        }
        ids::SERVER_REQUEST_MARKERS => {
            if calls_per_second(world, e, msg.name_id, 1) {
                send_markers_to_client(world, e);
            }
        }
        // TryDisableTransferProtectionOnLoaded: no Nexus transfers, never protected.
        ids::CLIENT_LOADING_COMPLETE => {}
        ids::CLIENT_KEEP_CONNECTION_ALIVE => {
            let now = world.resource::<SimTime>().seconds();
            if let Some(mut p) = world.get_mut::<Player>(e) {
                p.last_tick_time = Some(now);
            }
        }
        ids::ON_PLAYER_LANDED => {
            let velocity = NetReader::new(&msg.args).f32()?;
            // TODO ApplyFallDamageFromVelocity once there is a health model.
            let _ = velocity;
        }
        // RustEmojiLibrary.allServerEmoji is empty without server emoji files: no reply.
        ids::REQUEST_SERVER_EMOJI => {
            calls_per_second(world, e, msg.name_id, 1);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// port: BaseEntity.RPC_Server.CallsPerSecond.Test → TimeAverageValueLookup.TryIncrement
fn calls_per_second(world: &mut World, e: Entity, id: u32, limit: u64) -> bool {
    let now = f64::from(world.resource::<SimTime>().seconds());
    if world.get::<RpcHistory>(e).is_none() {
        world.entity_mut(e).insert(RpcHistory::default());
    }
    let Some(mut history) = world.get_mut::<RpcHistory>(e) else {
        return false;
    };
    match history.0.get_mut(&id) {
        None => {
            history.0.insert(
                id,
                TimeAverage {
                    next: 1,
                    ..Default::default()
                },
            );
            true
        }
        Some(v) => {
            if v.calculate(now) >= limit {
                return false;
            }
            v.next += 1;
            true
        }
    }
}

/// port: BasePlayer.SendMarkersToClient — no death note or points of interest yet, so an
/// empty `MapNoteList`, which encodes to no bytes.
fn send_markers_to_client(world: &mut World, e: Entity) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let args = match MapNoteList::default().to_bytes() {
        Ok(b) => b,
        Err(err) => return tracing::error!("encoding MapNoteList: {err}"),
    };
    let mut out = world.resource_mut::<Outbox>();
    rpc::client_rpc(&mut out, conn, id, rpc::CLIENT_RECEIVE_MARKERS, args);
}

fn note_once(world: &mut World, id: u32) {
    if !world.get_resource_or_init::<RpcNotes>().0.insert(id) {
        return;
    }
    match IGNORED.iter().find(|(i, _)| *i == id) {
        Some((_, name)) => tracing::info!("RPC {name} ignored in M1 (noted once)"),
        None => tracing::info!("RPC {id} has no M1 handler; ignored (noted once)"),
    }
}
