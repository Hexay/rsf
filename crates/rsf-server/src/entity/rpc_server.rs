//! Client→server RPCs: ServerMgr.OnRPCMessage → BaseEntity.SV_RPCMessage → the `[RPC_Server]`
//! handlers. Ids are `StringPool` hashes (out/truth/25675327/stringpool.json `byName`). The
//! table of what each RPC seen from a real client does is in docs/server/SERVER.md.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::loading::send_respawn_options;
use super::player::Player;
use super::rpc_inventory;
use super::time_average::TimeAverage;
use super::trees::{self, TreeManager};
use super::Networkable;
use crate::combat::map_markers;
use crate::sim::SimTime;

pub mod ids {
    pub const REQUEST_RESPAWN_INFORMATION: u32 = 52_352_806;
    pub const SERVER_REQUEST_MARKERS: u32 = 2_567_683_804;
    pub const SERVER_ADD_MARKER: u32 = 3_047_177_092;
    pub const SERVER_UPDATE_MARKER: u32 = 1_180_369_886;
    pub const SERVER_REMOVE_POINT_OF_INTEREST: u32 = 31_713_840;
    pub const SERVER_CLEAR_MAP_MARKERS: u32 = 706_157_120;
    pub const SERVER_CLEAR_POINTS_OF_INTEREST: u32 = 310_453_544;
    pub const SERVER_REQUEST_LOOT_COUNTDOWNS: u32 = 2_844_621_823;
    pub const CLIENT_LOADING_COMPLETE: u32 = 3_782_818_894;
    pub const SERVER_ON_CLIENT_DEMO_RECORDING_STATE_CHANGED: u32 = 2_895_394_689;
    pub const CLIENT_KEEP_CONNECTION_ALIVE: u32 = 935_768_323;
    pub const ON_PLAYER_LANDED: u32 = 1_998_170_713;
    pub const REQUEST_SERVER_EMOJI: u32 = 1_774_681_338;
    pub const SERVER_REQUEST_EMOJI_DATA: u32 = 2_192_544_725;
    pub const BROADCAST_SIGNAL_FROM_CLIENT: u32 = 1_552_640_099;
}

/// `server.maxpacketspersecond_rpc_signal`.
const MAX_SIGNALS_PER_SECOND: u64 = 30;

/// Seen from real clients, decoded by name only and ignored in M1 (no items, held entities,
/// deployables, trees, missions or Steam inventory); logged once each.
const IGNORED: &[(u32, &str)] = &[
    (
        643_458_331,
        "UpdateSteamInventory (SteamInventory: skin ownership, no reply)",
    ),
    (1_872_774_636, "DoPlace (planner/deployable)"),
    (
        232_075_937,
        "RPC_RequestQualityUpdate (GrowableEntity quality)",
    ),
    (3_010_584_743, "Ignite (campfire; torches are melee::toggle_light)"),
];

/// RPC ids already noted in the log.
#[derive(Resource, Debug, Default)]
pub struct RpcNotes(HashSet<u32>);

/// `BasePlayer.rpcHistory`.
#[derive(Component, Debug, Default)]
pub struct RpcHistory(HashMap<u32, TimeAverage>);

/// Why an RPC kicks: a bad message ("Invalid Packet: RPC Message": its header, or a read in the
/// generated conditionals), or a handler that threw (the generated `OnRpcMessage`'s "RPC Error
/// in <name>"). `Read` is a handler's read failure the router names after the RPC.
#[derive(Debug)]
pub enum RpcError {
    Invalid,
    Read,
    InHandler(&'static str),
}

impl From<rsf_net::NetError> for RpcError {
    fn from(_: rsf_net::NetError) -> Self {
        Self::Read
    }
}

/// The world-entity RPCs of the entity layer (the tree manager's). `false` when unhandled.
pub fn on_entity_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> bool {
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
#[crate::probe::hit]
pub fn on_player_rpc(world: &mut World, e: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    match msg.name_id {
        rpc_inventory::MOVE_ITEM => rpc_inventory::move_item(world, e, &msg.args)
            .map_err(|_| RpcError::InHandler("MoveItem"))?,
        rpc_inventory::SWAP_HOTBAR => super::swap_hotbar::swap_hotbar(world, e),
        ids::REQUEST_RESPAWN_INFORMATION => {
            if calls_per_second(world, e, msg.name_id, 1) {
                send_respawn_options(world, e);
            }
        }
        ids::SERVER_REQUEST_MARKERS => {
            if calls_per_second(world, e, msg.name_id, 1) {
                map_markers::send_markers_to_client(world, e);
            }
        }
        ids::SERVER_ADD_MARKER => {
            if calls_per_second(world, e, msg.name_id, 8) {
                map_markers::add_marker(world, e, &msg.args).map_err(|_| RpcError::InHandler("Server_AddMarker"))?;
            }
        }
        ids::SERVER_UPDATE_MARKER => {
            if calls_per_second(world, e, msg.name_id, 1) {
                map_markers::update_marker(world, e, &msg.args).map_err(|_| RpcError::InHandler("Server_UpdateMarker"))?;
            }
        }
        ids::SERVER_REMOVE_POINT_OF_INTEREST => {
            if calls_per_second(world, e, msg.name_id, 10) {
                map_markers::remove_point_of_interest(world, e, &msg.args)
                    .map_err(|_| RpcError::InHandler("Server_RemovePointOfInterest"))?;
            }
        }
        ids::SERVER_CLEAR_MAP_MARKERS => {
            if calls_per_second(world, e, msg.name_id, 1) {
                crate::combat::death_marker::clear(world, e);
            }
        }
        ids::SERVER_CLEAR_POINTS_OF_INTEREST => {
            if calls_per_second(world, e, msg.name_id, 8) {
                crate::combat::death_marker::clear_points_of_interest(world, e);
            }
        }
        ids::SERVER_REQUEST_LOOT_COUNTDOWNS => {
            if calls_per_second(world, e, msg.name_id, 2) {
                crate::loot::refresh::request_loot_countdowns(world, e, &msg.args).map_err(|_| RpcError::InHandler("Server_RequestLootCountdowns"))?;
            }
        }
        // TryDisableTransferProtectionOnLoaded: no Nexus transfers, never protected.
        ids::CLIENT_LOADING_COMPLETE => {}
        ids::SERVER_ON_CLIENT_DEMO_RECORDING_STATE_CHANGED => super::demo_snapshot::on_client_demo_recording_state_changed(world, e, &msg.args)?,
        ids::CLIENT_KEEP_CONNECTION_ALIVE => {
            let now = super::attack::attack_time(world);
            if let Some(mut p) = world.get_mut::<Player>(e) {
                p.last_tick_time = Some(now);
            }
        }
        ids::ON_PLAYER_LANDED => {
            let velocity = NetReader::new(&msg.args).f32()?;
            crate::combat::fall::on_player_landed(world, e, velocity);
        }
        ids::BROADCAST_SIGNAL_FROM_CLIENT => broadcast_signal_from_client(world, e, e, msg)?,
        ids::REQUEST_SERVER_EMOJI => {
            if calls_per_second(world, e, msg.name_id, 1) {
                crate::notify::server_emoji::request_server_emoji(world, e);
            }
        }
        ids::SERVER_REQUEST_EMOJI_DATA => {
            if calls_per_second(world, e, msg.name_id, 3) {
                crate::notify::server_emoji::server_request_emoji_data(world, e, &msg.args)?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// port: BaseEntity.BroadcastSignalFromClient — on `target`, the sender's player or an entity it
/// owns or sits on (`FromOwnerOrMounted`, `vehicle::from_mounted`), rate-limited on the player's `rpcHistory`;
/// `BaseProjectile.BroadcastSignalFromClientFilter` drops `Signal.Attack` (CLProject's own).
#[crate::probe::hit]
pub fn broadcast_signal_from_client(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<(), RpcError> {
    if !calls_per_second(world, player, msg.name_id, MAX_SIGNALS_PER_SECOND) {
        return Ok(());
    }
    let mut r = NetReader::new(&msg.args);
    let (signal, arg) = r
        .i32()
        .and_then(|s| Ok((s, r.game_string(256)?)))
        .map_err(|_| RpcError::InHandler("BroadcastSignalFromClient"))?;
    let gun = world
        .get::<Networkable>(target)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("BaseProjectile") || p.is("BallistaGun"));
    if gun && signal == SIGNAL_ATTACK {
        return Ok(());
    }
    let source = world.get::<Player>(player).map_or(0, |p| p.userid);
    super::rpc::signal_broadcast(world, target, signal, &arg, source);
    crate::animal::brain::fire::on_received_signal_server(world, target, signal);
    crate::weapons::chainsaw::on_received_signal_server(world, target, signal);
    Ok(())
}

/// `BaseEntity.Signal.Attack`.
const SIGNAL_ATTACK: i32 = 0;

/// port: BaseEntity.RPC_Server.CallsPerSecond.Test → TimeAverageValueLookup.TryIncrement
#[crate::probe::hit]
pub fn calls_per_second(world: &mut World, e: Entity, id: u32, limit: u64) -> bool {
    let now = f64::from(world.resource::<SimTime>().seconds());
    if world.get::<RpcHistory>(e).is_none() {
        world.entity_mut(e).insert(RpcHistory::default());
    }
    let Some(mut history) = world.get_mut::<RpcHistory>(e) else {
        return false;
    };
    match history.0.get_mut(&id) {
        None => {
            history.0.insert(id, TimeAverage::once());
            true
        }
        Some(v) => {
            if v.calculate(now) >= limit {
                return false;
            }
            v.increment();
            true
        }
    }
}

/// port: BasePlayer.ResetAntiHack (OnDisconnected → RemoveFromPlayerCache): a reconnect into the same player
/// counts afresh. The AntiHack states stay: `ActivePlayerInd` is already -1 at vanilla's only call, which
/// skips them (PlayerInit renews them, `antihack_life::reset`).
#[crate::probe::hit]
pub fn reset_anti_hack(world: &mut World, player: Entity) {
    if let Some(mut history) = world.get_mut::<RpcHistory>(player) {
        history.0.clear();
    }
}

pub fn note_once(world: &mut World, id: u32) {
    if !world.get_resource_or_init::<RpcNotes>().0.insert(id) {
        return;
    }
    match IGNORED.iter().find(|(i, _)| *i == id) {
        Some((_, name)) => tracing::info!("RPC {name} ignored in M1 (noted once)"),
        None => tracing::info!("RPC {id} has no M1 handler; ignored (noted once)"),
    }
}
