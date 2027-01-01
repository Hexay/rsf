//! Client→server RPCs: ServerMgr.OnRPCMessage → BaseEntity.SV_RPCMessage → the entity's
//! `[RPC_Server]` handler. The player's own and the tree manager's live in
//! `entity::rpc_server`; the gameplay ones (melee, pickups, loot) are routed here.

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use crate::entity::groups::SubscriberIndex;
use crate::entity::inventory::server_update;
use crate::entity::rpc_inventory::{self, ITEM_CMD, MOVE_ITEM};
use crate::entity::rpc_server::{RpcError, note_once, on_entity_rpc, on_player_rpc};
use crate::entity::{NetId, NetIndex};
use crate::loot::{panel, pickup};
use crate::melee;
use crate::net::ConnId;
use crate::vehicle::{horse_claim, horse_lead};
use crate::vehicle::horse_inventory::loot as horse_loot;

const INVALID: &str = "Invalid Packet: RPC Message";

/// port: ServerMgr.OnRPCMessage — the kick reason when the message or its handler threw.
#[crate::probe::hit]
pub fn on_rpc_message(world: &mut World, conn: ConnId, data: &[u8]) -> Option<String> {
    let Ok(msg) = RpcMessage::decode(data) else {
        return Some(INVALID.to_owned());
    };
    match route(world, conn, &msg) {
        Ok(()) => None,
        Err(RpcError::Invalid) => Some(INVALID.to_owned()),
        Err(RpcError::InHandler(name)) => Some(format!("RPC Error in {name}")),
        Err(RpcError::Read) => Some(format!(
            "RPC Error in {}",
            crate::rpc_surface::method_name(msg.name_id).unwrap_or("?")
        )),
    }
}

/// An unknown target or a connection without a player is dropped, and every RPC of a stalled player
/// (SV_RPCMessage at `antihack.rpcstallmode` 1), its ClientKeepConnectionAlive included.
fn route(world: &mut World, conn: ConnId, msg: &RpcMessage) -> Result<(), RpcError> {
    let Some(&target) = world.resource::<NetIndex>().0.get(&NetId(msg.entity)) else {
        return Ok(());
    };
    let Some(&player) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return Ok(());
    };
    if crate::entity::player_stall::is_stalled(world, player) {
        return Ok(());
    }
    if msg.name_id == world.resource::<crate::truth::StringPool>().get("SV_RequestFile") {
        return crate::entity::file_request::sv_request_file(world, conn, target, msg)
            .map_err(|_| RpcError::InHandler("SV_RequestFile"));
    }
    if crate::vehicle::climb::on_rpc(world, player, target, msg)? {
        return Ok(());
    }
    if target == player {
        // An item from the open loot panel: PlayerInventory.FindItemByUID's loot branch.
        if msg.name_id == MOVE_ITEM {
            let table = crate::deployable::farm::mixing_slots::watch(world, player);
            let running = crate::io::recycler_input::watch(world, player);
            let moved = panel::move_from_loot(world, player, &msg.args).and_then(|done| if done { Ok(()) } else { rpc_inventory::move_item(world, player, &msg.args) });
            crate::deployable::farm::mixing_slots::moved(world, table);
            crate::io::recycler_input::moved(world, running);
            return moved.map_err(|_| RpcError::InHandler("MoveItem"));
        }
        if msg.name_id == ITEM_CMD {
            let cmd = rpc_inventory::item_cmd(world, player, &msg.args)
                .map_err(|_| RpcError::InHandler("ItemCmd"))?;
            if let Some((uid, cmd)) = cmd {
                crate::item_mod::server_command(world, player, uid, &cmd);
                crate::guns::server_command(world, player, uid, &cmd);
                crate::weapons::flamethrower::server_command(world, player, uid, &cmd);
                crate::weapons::chainsaw::server_command(world, player, uid, &cmd);
                crate::item_menu::server_command(world, player, uid, &cmd);
                crate::item::removes::do_removes(world);
                server_update(world, player);
            }
            return Ok(());
        }
        if crate::guns::on_player_rpc(world, player, msg)?
            || crate::notify::on_player_rpc(world, player, msg)?
            || on_player_rpc(world, player, msg)?
            || crate::entity::player_actions::on_rpc(world, player, target, msg)?
            || crate::entity::accessory::on_rpc(world, player, msg)?
        {
            return Ok(());
        }
    } else if msg.name_id == crate::entity::rpc_server::ids::BROADCAST_SIGNAL_FROM_CLIENT
        && (crate::entity::held::owner_player(world, target) == Some(player) || crate::vehicle::from_mounted(world, target, player))
    {
        return crate::entity::rpc_server::broadcast_signal_from_client(world, player, target, msg);
    } else if on_gameplay_rpc(world, player, target, msg)?
        || crate::base::on_rpc(world, player, target, msg)?
        || crate::io::door::on_rpc(world, player, target, msg)?
        || crate::privilege::on_rpc(world, player, target, msg).map_err(RpcError::InHandler)?
        || crate::vehicle::on_rpc(world, player, target, msg)?
        || crate::deployable::on_rpc(world, player, target, msg)?
        || crate::entity::player_actions::on_other_player_rpc(world, player, target, msg)?
        || crate::admin::paste::on_rpc(world, player, target, msg)?
        || crate::teams::console::on_rpc(world, player, target, msg)
        || crate::notify::contacts_rpc::on_rpc(world, player, target, msg)?
        || crate::clans::rpc::on_rpc(world, player, target, msg)?
        || crate::livestock::on_rpc(world, player, target, msg)?
        || crate::npc::talking::on_rpc(world, player, target, msg)?
        || crate::events::excavator_signal::on_rpc(world, player, target, msg)?
        || on_entity_rpc(world, player, target, msg)
    {
        return Ok(());
    }
    if crate::item_act::on_rpc(world, player, target, msg)? {
        return Ok(());
    }
    if crate::rpc_surface::dispatch::unported(world, player, target, msg)? {
        return Ok(());
    }
    note_once(world, msg.name_id);
    Ok(())
}

/// `OnRpcMessage` of the simulated world entities; `false` when unhandled.
fn on_gameplay_rpc(
    world: &mut World,
    player: Entity,
    target: Entity,
    msg: &RpcMessage,
) -> Result<bool, RpcError> {
    if crate::guns::on_weapon_rpc(world, player, target, msg)?
        || crate::weapons::on_weapon_rpc(world, player, target, msg)?
        || crate::metabolism::medical::on_rpc(world, player, target, msg)?
        || crate::liquid::on_rpc(world, player, target, msg)?
    {
        return Ok(true);
    }
    match msg.name_id {
        melee::IGNITE | melee::EXTINGUISH
            if crate::entity::torch::is_toggleable(world, target) =>
        {
            melee::toggle_light(world, player, target, msg.name_id == melee::IGNITE);
            Ok(true)
        }
        melee::PLAYER_ATTACK if world.get::<crate::entity::held::Held>(target).is_some() => {
            melee::player_attack(world, player, target, &msg.args)
                .map_err(|_| RpcError::InHandler("PlayerAttack"))?;
            Ok(true)
        }
        crate::building::planner::DO_PLACE
            if world.get::<crate::entity::held::Held>(target).is_some() =>
        {
            crate::building::planner::do_place(world, player, target, &msg.args)
                .map_err(|_| RpcError::InHandler("DoPlace"))?;
            Ok(true)
        }
        crate::building::hold_place::START_DURATION_PLACE
            if crate::deployable::ctx::is(world, target, "Planner") =>
        {
            crate::building::hold_place::start_duration_place(world, player, target);
            Ok(true)
        }
        crate::building::hammer::DO_UPGRADE_TO_GRADE
            if world.get::<crate::building::Block>(target).is_some() =>
        {
            crate::building::hammer::do_upgrade_to_grade(world, player, target, &msg.args)
                .map_err(|_| RpcError::InHandler("DoUpgradeToGrade"))?;
            Ok(true)
        }
        crate::building::simple_upgrade::DO_SIMPLE_UPGRADE
            if crate::building::simple_upgrade::is_upgradable(world, target) =>
        {
            crate::building::simple_upgrade::do_simple_upgrade(world, player, target, &msg.args)
                .map_err(|_| RpcError::InHandler("DoSimpleUpgrade"))?;
            Ok(true)
        }
        crate::building::hammer::DO_ROTATION
            if world.get::<crate::building::Block>(target).is_some() =>
        {
            crate::building::hammer::do_rotation(world, player, target);
            Ok(true)
        }
        crate::building::demolish::DO_DEMOLISH | crate::building::demolish::DO_IMMEDIATE_DEMOLISH
            if crate::building::demolish::is_decay_entity(world, target) =>
        {
            crate::building::demolish::on_rpc(world, player, target, msg.name_id);
            Ok(true)
        }
        crate::farming::rpc::RPC_REQUEST_QUALITY_UPDATE => Ok(
            crate::farming::rpc::request_quality_update(world, player, target),
        ),
        pickup::PICKUP => Ok(pickup::on_pickup(world, player, target)),
        pickup::PICKUP_EAT => Ok(pickup::on_collectible(world, player, target, true)),
        panel::RPC_OPEN_LOOT => Ok(panel::rpc_open_loot(world, player, target)
            || crate::loot::container_io::rpc_open_loot(world, player, target)
            || crate::io::industrial::crafter_rpc::rpc_open_loot(world, player, target)
            || crate::deployable::display::vending::rpc_open_loot(world, player, target)
            || crate::combat::drop_loot::rpc_open_loot(world, player, target)
            || crate::loot::world_loot::rpc_open_loot(world, player, target)),
        crate::loot::drone::SV_OPEN_STORAGE => Ok(crate::loot::drone::on_rpc(world, player, target)),
        horse_loot::SERVER_OPEN_LOOT => horse_loot::server_open_loot(world, player, target, crate::vector::RpcRead(msg.args.clone()))
            .map_err(|_| RpcError::InHandler("SERVER_OpenLoot")),
        horse_claim::SERVER_CLAIM => horse_claim::server_claim(world, player, target, crate::vector::RpcRead(msg.args.clone())),
        horse_claim::SERVER_REQUEST_SADDLE_SWAP => {
            horse_claim::server_request_saddle_swap(world, player, target, crate::vector::RpcRead(msg.args.clone()))
        }
        #[cfg(feature = "physx")]
        crate::vehicle::horse_tow::SERVER_REQUEST_TOW | crate::vehicle::horse_tow::SERVER_REQUEST_DETACH => {
            crate::vehicle::horse_tow::on_rpc(world, player, target, msg)
        }
        horse_lead::SERVER_LEAD => horse_lead::server_lead(world, player, target, msg),
        crate::persist::sleeper_loot::RPC_LOOT_PLAYER => Ok(
            crate::persist::sleeper_loot::rpc_loot_player(world, player, target),
        ),
        crate::notify::gesture_rps::REQUEST_JOIN_GESTURE => crate::notify::gesture_rps::rpc_join(world, player, target, &msg.args),
        crate::combat::assist::RPC_ASSIST => Ok(crate::combat::assist::rpc_assist(world, player, target)),
        crate::combat::corpse_loot::RPC_LOOT_CORPSE => Ok(crate::combat::corpse_loot::rpc_loot_corpse(world, player, target)),
        _ => Ok(false),
    }
}
