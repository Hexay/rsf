//! Building planner placement (M3 W2): `Planner.DoPlace` → `Construction.UpdatePlacement` over
//! sockets, socket mods, deploy volumes and proximity, then `SpawnConstruction` with payment and
//! `BuildingManager` buildings. Data model and status: docs/server/BUILDING.md.
//!
//! The socket link graph (`EntityLink`) and stability are W3's (`crate::stability`): a placed
//! entity's `Links.links[i]` belongs to `Construction.sockets[i]` (one shared list, `source`).

pub mod block;
pub mod block_port;
pub mod blocked_by;
pub mod boat_socket;
pub mod build;
pub mod building_port;
pub mod convars;
pub mod defs;
pub mod demolish;
pub mod entity_prevent;
pub mod errors;
pub mod geom;
pub mod ground_watch;
pub mod ground_watch_port;
pub mod construction_port;
pub mod hammer;
pub mod hold_place;
pub mod inside;
mod json;
pub mod load;
mod load_bake;
pub mod los;
pub mod manager;
pub mod monument_tag;
pub mod pay;
pub mod placement;
pub mod planner;
pub mod proximity;
pub mod rays;
pub mod redirect_check;
pub mod redirect_swap;
pub mod simple_upgrade;
pub mod skin;
pub mod socket;
pub mod socket_def;
pub mod socket_mod;
pub mod socket_mod_attraction;
mod socket_mod_overlap;
mod socket_snap;
pub mod source;
pub mod spawn;
pub mod target;
pub mod tier_upgrade;
pub mod unplanned;
mod upgrade_vector;
pub mod valid_point;
pub mod vis;
pub mod volume;
pub mod wallpaper;
pub mod world_list;

use bevy_ecs::prelude::*;

pub use block::{Block, Decay, Placed, save};
pub use defs::{BuildingDefs, Construction};
pub use manager::BuildingManager;

use crate::physics::Physics;

/// What placement code reads: the world, physics, the constructions, and the
/// `Construction.lastPlacementError` slot it writes.
pub struct Cx<'w> {
    pub world: &'w World,
    pub phys: &'w Physics,
    pub defs: &'w BuildingDefs,
    pub error: errors::ErrorSlot,
}

impl<'w> Cx<'w> {
    pub fn new(world: &'w World) -> Option<Self> {
        Some(Self {
            world,
            phys: world.get_resource::<Physics>()?,
            defs: world.get_resource::<BuildingDefs>()?,
            error: errors::ErrorSlot::default(),
        })
    }

    pub fn game(&self) -> rsf_physics::game::GamePhysics<'w> {
        rsf_physics::game::GamePhysics::new(&self.phys.world)
    }
}
