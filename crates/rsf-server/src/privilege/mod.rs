//! Building privilege (M4 W1): the tool cupboard (`BuildingPrivlidge`: authorisation RPCs,
//! group upkeep, snapshot), privilege lookups and the building-blocked checks placement, the
//! hammer and demolish make, upkeep paid from the cupboard, and `DecayEntity` decay.
//! Status and data: docs/server/PRIVILEGE.md.

pub mod auth_list;
pub mod cache_port;
pub mod convars;
pub mod cupboard;
pub mod cycle;
pub mod decay;
pub mod decay_grade_port;
pub mod decay_entity_port;
pub mod decay_load;
pub mod defs;
pub mod lookup;
pub mod outside;
pub mod pay;
pub mod player_boat;
pub mod privilege_port;
pub mod rpc;
pub mod save;
pub mod upkeep;
pub mod vehicle_privilege;

use bevy_ecs::prelude::*;

pub use convars::UpkeepConvars;
pub use cupboard::Privilege;
pub use decay::DecayState;
pub use defs::DecayDefs;
pub use rpc::on_rpc;
pub use save::{refresh_protected_minutes, save};

/// `ServerInit` of cupboards and decay entities. Called by `lifecycle::server_init`.
pub fn server_init(world: &mut World, e: Entity) {
    cupboard::server_init(world, e);
    crate::building::world_list::server_init(world, e);
    decay::server_init(world, e);
}

/// Per frame (Inbound, after stability): the cupboards' delayed updates, then the decay cycle.
pub fn frame(world: &mut World) {
    cupboard::run_delayed_updates(world);
    cycle::frames(world);
}
