//! Vending machines (`rsf_deploy::vending`), shop front trades; stashes and door closers. Market
//! terminals are not ported (docs/server/DEPLOYABLES.md); camper beds are `base::bag_camper`, mannequins and weapon
//! racks are `deployable::racks`, mailboxes `deployable::mailbox`.

pub mod confetti;
mod misc;
pub mod shopfront;
pub mod shopfront_items;
pub mod stash;
pub mod vending;
pub(super) mod vending_admin;
pub mod vending_defs;
pub(crate) mod vending_drone;
pub mod vending_env;
pub mod vending_guard;
pub mod vending_invisible;
pub(crate) mod vending_items;
mod vending_load;
pub mod vending_marker;
mod vending_save;
pub mod vending_scenario;
mod vending_vector;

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
        "ShopFront.AcceptClicked" => shopfront::accept_clicked,
        "ShopFront.CancelClicked" => shopfront::cancel_clicked,
        "ConfettiCannon.Blast" => confetti::rpc_blast,
        "StashContainer.RPC_HideStash" => stash::hide_stash,
        "DoorCloser.RPC_Take" => misc::door_closer_take,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// on an InvisibleVendingMachine: [`Timer::InvisibleCompletePendingOrder`] ([`order_timer`])
    CompletePendingOrder,
    InvisibleCompletePendingOrder,
    /// `OnInventoryDirty`
    FullUpdate,
    InstallFromVendingOrders,
    CheckSellOrderRefresh,
    CompleteTrade,
    RemoveFromNetworkRange,
    /// on the player
    CheckStashReveal,
    SendClose,
    /// on the door: `ForceOpenNPCDoor`
    CloseRequest,
    TriggerBlast,
    ClearBusy,
}

impl Timer {
    pub const ALL: [Self; 11] = [
        Self::CheckSellOrderRefresh,
        Self::TriggerBlast,
        Self::ClearBusy,
        Self::CheckStashReveal,
        Self::CompletePendingOrder,
        Self::InvisibleCompletePendingOrder,
        Self::FullUpdate,
        Self::CompleteTrade,
        Self::RemoveFromNetworkRange,
        Self::SendClose,
        Self::CloseRequest,
    ];

    pub fn method(self) -> Option<&'static str> {
        Some(match self {
            Self::CompletePendingOrder => "VendingMachine.CompletePendingOrder",
            Self::InvisibleCompletePendingOrder => "InvisibleVendingMachine.CompletePendingOrder",
            Self::FullUpdate => "VendingMachine.FullUpdate",
            Self::CompleteTrade => "ShopFront.CompleteTrade",
            Self::RemoveFromNetworkRange => "StashContainer.RemoveFromNetworkRange",
            Self::CheckStashReveal => "BasePlayer.CheckStashRevealInvoke",
            Self::SendClose => "DoorCloser.SendClose",
            Self::CloseRequest => "Door.CloseRequest",
            Self::TriggerBlast => "ConfettiCannon.TriggerBlast",
            Self::ClearBusy => "ConfettiCannon.ClearBusy",
            Self::CheckSellOrderRefresh => vending_invisible::CHECK_SELL_ORDER_REFRESH,
            // its own lockstep path: `lockstep_install`, `hand_install_to_lockstep`
            Self::InstallFromVendingOrders => return None,
        })
    }
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Display(t)
}

/// `CompletePendingOrder` under its declaring type (InvisibleVendingMachine overrides it).
pub(super) fn order_timer(world: &World, e: Entity) -> Timer {
    if vending_invisible::is_invisible(world, e) {
        Timer::InvisibleCompletePendingOrder
    } else {
        Timer::CompletePendingOrder
    }
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::CompletePendingOrder | Timer::InvisibleCompletePendingOrder => vending::complete_pending_order(world, e),
        Timer::FullUpdate => {
            vending_env::with_machine(world, e, rsf_deploy::vending::full_update);
        }
        Timer::InstallFromVendingOrders => vending_load::run_npc(world, e, "InstallFromVendingOrders"),
        Timer::CheckSellOrderRefresh => vending_invisible::check_sell_order_refresh(world, e),
        Timer::CompleteTrade => shopfront::complete_trade(world, e),
        Timer::RemoveFromNetworkRange => stash::remove_from_network_range(world, e),
        Timer::CheckStashReveal => stash::check_stash_reveal(world, e),
        Timer::TriggerBlast => confetti::trigger_blast(world, e),
        Timer::ClearBusy => confetti::clear_busy(world, e),
        Timer::SendClose => crate::base::door_model::closer_send_close(world, e),
        Timer::CloseRequest => {
            crate::base::door_model::with_door(world, e, |env, d| rsf_deploy::doors::close_request(env, d));
        }
    }
}

/// Lockstep's `InvokeHandler` runs of the NPC machines' `Refill` and `HourCheck`.
pub fn run_npc_invoke(world: &mut World, e: Entity, method: &str) {
    vending_load::run_npc(world, e, method);
}

pub use vending_load::refill_invoke;

/// `ItemContainer.MarkDirty` of a looted machine's inventory → `OnInventoryDirty`: the pending
/// `FullUpdate` moves to 0.2 s from now.
pub fn on_loot_dirty(world: &mut World, e: Entity) {
    if world.get::<vending::Vending>(e).is_some() {
        super::ctx::cancel(world, e, timer(Timer::FullUpdate));
        super::ctx::invoke(world, e, timer(Timer::FullUpdate), 0.2);
    }
}

pub use vending_drone::on_physics_neighbour_changed;

/// `NPCVendingMachine.RefillTime` of an NPC machine prefab (lockstep's boot invokes).
pub fn refill_time(world: &World, prefab: u32) -> Option<f32> {
    vending_load::refill_time(world, prefab)
}

/// `CheckSellOrderRefresh` of a machine prefab with `canRefreshOrders` (lockstep's boot invokes).
pub fn order_refresh(world: &World, prefab: u32) -> Option<(&'static str, f32, f32, f32)> {
    let d = world.get_resource::<vending_defs::VendingDefs>()?.by_prefab.get(&prefab)?;
    let every = vending_invisible::REFRESH_CHECK;
    d.block_refresh_on_load.then_some((vending_invisible::CHECK_SELL_ORDER_REFRESH, every, every, 0.0))
}

/// `PostServerLoad` of the loaded machines.
pub fn post_server_load(world: &mut World) {
    vending_load::post_server_load(world);
}

/// Lockstep's start list owns the loaded NPC machines' `InstallFromVendingOrders` (its
/// `InvokeHandler` order): their pending family timers go.
pub fn hand_install_to_lockstep(world: &mut World) {
    let es: Vec<Entity> = world.query_filtered::<Entity, With<vending::Vending>>().iter(world).collect();
    for e in es {
        super::ctx::cancel(world, e, timer(Timer::InstallFromVendingOrders));
    }
}

/// The start list's `NPCVendingMachine.InstallFromVendingOrders`: as `post_server_load` decides.
pub fn lockstep_install(world: &mut World, e: Entity) {
    vending_load::lockstep_install(world, e);
}

pub fn server_init(world: &mut World, e: Entity) {
    vending_load::server_init(world, e);
    stash::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    vending_save::save(world, e, info, msg);
    vending_marker::save(world, e, msg);
}
