//! A ship's escape boat let go: `RHIB.Server_Release`.

use bevy_ecs::prelude::*;

use super::Engine;
use crate::entity::invoke::Invoke;
use crate::rpc_surface::{Guard, guards::test_named};

/// `Server_Release`'s delayed call
pub const CENTRE_BACK: &str = "RHIB.<Server_Release>b__17_0";
const LOWERED_FOR: f32 = 3.0;
const LOWERED_BY: f32 = 7.0;

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    if world.resource::<crate::truth::StringPool>().get("Server_Release") != name || !crate::deployable::ctx::is(world, target, "RHIB") {
        return false;
    }
    if test_named(world, player, target, "Server_Release", Guard::IsVisible(6.0)) {
        server_release(world, target);
    } else {
        tracing::debug!(target: "rsf_server::validate", "Server_Release: attribute guard");
    }
    true
}

/// port: RHIB.Server_Release
#[crate::probe::hit]
fn server_release(world: &mut World, boat: Entity) {
    if crate::entity::bounds::parent_entity(world, boat).is_none() {
        return;
    }
    crate::children::parenting::set_parent(world, boat, None, 0, true, true);
    set_lowered(world, boat, true);
    #[cfg(feature = "physx")]
    {
        crate::item_physics::physx::boat::joins_at_rest(world, boat);
        crate::item_physics::physx::buoyancy::wake(world, boat);
    }
    crate::entity::invoke_lockstep::invoke(world, boat, Invoke::RhibCentreBack, LOWERED_FOR);
}

/// `Server_Release`'s delayed call: `centerOfMass` back to the prefab's.
pub fn centre_back(world: &mut World, boat: Entity) {
    set_lowered(world, boat, false);
    #[cfg(feature = "physx")]
    crate::item_physics::physx::boat_com::assign(world, boat);
}

fn set_lowered(world: &mut World, boat: Entity, on: bool) {
    if let Some(mut e) = world.get_mut::<Engine>(boat) {
        e.0.boat.com_lowered = on;
    }
}

/// How far below the prefab's `boat`'s centre of mass is now.
pub fn lowered_by(world: &World, boat: Entity) -> f32 {
    world.get::<Engine>(boat).filter(|e| e.0.boat.com_lowered).map_or(0.0, |_| LOWERED_BY)
}
