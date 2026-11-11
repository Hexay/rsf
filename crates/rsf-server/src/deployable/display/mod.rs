//! Vending machines; stashes and door closers. Shop fronts, market terminals, mannequins, weapon
//! racks, mailboxes and camper beds are not ported (docs/server/DEPLOYABLES.md).

mod misc;
mod vending;
mod vending_admin;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "VendingMachine.BuyItem" => vending::buy_item,
        "VendingMachine.BuyItemRentableShop" => vending::buy_item_rentable_shop,
        "VendingMachine.TransactionStart" => vending::transaction_start,
        "VendingMachine.RPC_OpenShop" | "VendingMachine.RPC_OpenShopNoLOS" => vending::rpc_open_shop,
        "VendingMachine.RPC_OpenAdmin" => vending::rpc_open_admin,
        "VendingMachine.RPC_RotateVM" => vending::rpc_rotate_vm,
        "VendingMachine.SV_RequestPurchaseData" => vending_admin::request_purchase_data,
        "VendingMachine.SV_RequestLongTermData" => vending_admin::request_long_term_data,
        "VendingMachine.RPC_AddSellOrder" => vending_admin::add_sell_order,
        "VendingMachine.RPC_DeleteSellOrder" => vending_admin::delete_sell_order,
        "VendingMachine.RPC_DeleteAllSellOrders" => vending_admin::delete_all_sell_orders,
        "VendingMachine.RPC_MoveSellOrder" => vending_admin::move_sell_order,
        "VendingMachine.RPC_Broadcast" => vending_admin::broadcast,
        "VendingMachine.RPC_SetSkinMode" => vending_admin::set_skin_mode,
        "VendingMachine.RPC_UpdateShopName" => vending_admin::update_shop_name,
        "StashContainer.RPC_HideStash" => misc::hide_stash,
        "DoorCloser.RPC_Take" => misc::door_closer_take,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `VendingMachine.CompletePendingOrder`
    CompletePendingOrder,
    /// `StashContainer.RemoveFromNetworkRange`
    RemoveFromNetworkRange,
    /// `DoorCloser.SendClose`
    SendClose,
    /// `Door.CloseRequest` (on the door: `ForceOpenNPCDoor`)
    CloseRequest,
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Display(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::CompletePendingOrder => vending::complete_pending_order(world, e),
        Timer::RemoveFromNetworkRange => misc::remove_from_network_range(world, e),
        Timer::SendClose => crate::base::door_model::closer_send_close(world, e),
        Timer::CloseRequest => {
            crate::base::door_model::with_door(world, e, |env, d| rsf_deploy::doors::close_request(env, d));
        }
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    vending::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    vending::save(world, e, info, msg);
}
