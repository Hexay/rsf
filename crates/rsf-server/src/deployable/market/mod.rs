//! The drone marketplace: its terminals (`terminal`, `purchase`), charge (`marketplace`) and drones: the errand (`drone`,
//! `drone_state`, `drone_route`), the motors (`drone_motors`) and the body they push (`drone_step`).

pub mod drone;
pub mod drone_motors;
pub mod drone_net;
pub mod drone_route;
pub mod drone_state;
pub mod drone_step;
mod drone_vector;
mod market_vector;
pub mod marketplace;
pub mod purchase;
pub mod terminal;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::{Handler, ctx};
use crate::entity::save::SaveInfo;

/// Classes whose raw fields these modules read (`PrefabInfo::io`).
pub const RAW_FIELD_TYPES: [&str; 3] = [marketplace::CLASS, terminal::CLASS, marketplace::DRONE];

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
    /// `DeliveryDrone.Think`
    Think,
}

impl Timer {
    pub const ALL: [Self; 3] = [Self::CheckForExpiredOrders, Self::ServerChargeTick, Self::Think];

    pub fn method(self) -> &'static str {
        match self {
            Self::CheckForExpiredOrders => "MarketTerminal.CheckForExpiredOrders",
            Self::ServerChargeTick => "Marketplace.ServerChargeTick",
            Self::Think => "DeliveryDrone.Think",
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
        Timer::Think => drone::think(world, e),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    if ctx::is(world, e, marketplace::CLASS) {
        marketplace::server_init(world, e);
    } else if ctx::is(world, e, terminal::CLASS) {
        terminal::server_init(world, e);
    } else if ctx::is(world, e, marketplace::DRONE) {
        drone_state::server_init(world, e);
    } else if ctx::is(world, e, drone_net::MARKER) {
        drone_net::marker_server_init(world, e);
    }
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if ctx::is(world, e, terminal::CLASS) {
        terminal::save(world, e, info, msg);
    } else if ctx::is(world, e, marketplace::CLASS) {
        marketplace::save(msg);
    } else if ctx::is(world, e, marketplace::DRONE) {
        drone_net::save(world, e, info, msg);
    }
}
