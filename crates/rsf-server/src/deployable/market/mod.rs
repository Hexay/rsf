//! The drone marketplace: its terminals (`terminal`, `purchase`), charge and drones (`marketplace`).
//! TODO(exact): the drone stands at its launch point (DeliveryDrone.Think, Drone.Update_Server and FixedUpdate are not
//! ported), so an order ends by its 300 s expiry and never by `CompleteOrder`.

pub mod marketplace;
pub mod purchase;
pub mod terminal;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::{Handler, ctx};
use crate::entity::save::SaveInfo;

/// Classes whose raw fields these modules read (`PrefabInfo::io`).
pub const RAW_FIELD_TYPES: [&str; 2] = [marketplace::CLASS, terminal::CLASS];

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "MarketTerminal.Server_TryOpenMarket" => purchase::try_open_market,
        "MarketTerminal.Server_Purchase" => purchase::purchase,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `MarketTerminal.CheckForExpiredOrders`
    CheckForExpiredOrders,
    /// `Marketplace.ServerChargeTick`
    ServerChargeTick,
}

impl Timer {
    pub const ALL: [Self; 2] = [Self::CheckForExpiredOrders, Self::ServerChargeTick];

    pub fn method(self) -> &'static str {
        match self {
            Self::CheckForExpiredOrders => "MarketTerminal.CheckForExpiredOrders",
            Self::ServerChargeTick => "Marketplace.ServerChargeTick",
        }
    }
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Market(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::CheckForExpiredOrders => terminal::check_for_expired_orders(world, e),
        Timer::ServerChargeTick => marketplace::server_charge_tick(world, e),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    if ctx::is(world, e, marketplace::CLASS) {
        marketplace::server_init(world, e);
    } else if ctx::is(world, e, terminal::CLASS) {
        terminal::server_init(world, e);
    }
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if ctx::is(world, e, terminal::CLASS) {
        terminal::save(world, e, info, msg);
    } else if !info.for_disk && ctx::is(world, e, marketplace::DRONE) {
        // DeliveryDrone.Save writes it forDisk only
        msg.delivery_drone = None;
    }
}
