//! Building planner placement (M3 W2): `Planner.DoPlace` → `Construction.UpdatePlacement` over
//! sockets, socket mods, deploy volumes and proximity, then `SpawnConstruction` with payment and
//! `BuildingManager` buildings. Data model and status: docs/server/BUILDING.md.
//!
//! The socket link graph (`EntityLink`) and stability are W3's (`crate::stability`): a placed
//! entity's `Links.links[i]` belongs to `Construction.sockets[i]` (both are building.json order).

pub mod block;
pub mod build;
pub mod defs;
pub mod errors;
pub mod geom;
pub mod growable;
mod json;
pub mod load;
mod load_bake;
pub mod los;
pub mod manager;
pub mod pay;
pub mod placement;
pub mod planner;
pub mod proximity;
pub mod rays;
pub mod socket;
pub mod socket_def;
pub mod socket_mod;
mod socket_mod_overlap;
pub mod spawn;
pub mod target;
pub mod vis;
pub mod volume;

use bevy_ecs::prelude::*;

pub use block::{Block, Decay, Placed, save};
pub use defs::{BuildingDefs, Construction};
pub use manager::BuildingManager;

use crate::physics::Physics;
use crate::stability::BlockDefs;

/// What placement code reads: the world, physics, both definition sets, and the
/// `Construction.lastPlacementError` slot it writes.
pub struct Cx<'w> {
    pub world: &'w World,
    pub phys: &'w Physics,
    pub defs: &'w BuildingDefs,
    pub blocks: &'w BlockDefs,
    pub error: errors::ErrorSlot,
}

impl<'w> Cx<'w> {
    pub fn new(world: &'w World) -> Option<Self> {
        Some(Self {
            world,
            phys: world.get_resource::<Physics>()?,
            defs: world.get_resource::<BuildingDefs>()?,
            blocks: world.get_resource::<BlockDefs>()?,
            error: errors::ErrorSlot::default(),
        })
    }

    pub fn game(&self) -> rsf_physics::game::GamePhysics<'w> {
        rsf_physics::game::GamePhysics::new(&self.phys.world)
    }
}
