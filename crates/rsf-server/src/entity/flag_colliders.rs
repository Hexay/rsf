//! Solids a prefab's server-side `EntityFlag_Toggle`s switch with the entity's flags: a shop's shutters, a barbecue's lid.
//! TODO(exact): a hackable crate and a drone have a Rigidbody, a ram's head hangs on the ram's: what switching a solid
//! does to its mass and contacts isn't known. The crate's laptop has two toggles besides, so its state is the last
//! change's, not the flags'.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part};

use crate::base::flags;
use crate::deployable::ctx;
use crate::truth::vehicle_parts::{FlagToggle, set_active};

/// Switched by code of their own (`elevator::colliders`, `boat_netting`), on another entity's Rigidbody, or posed as a door.
/// TODO(exact): an open small ramp's `preventBuilding`, beside `door_colliders`' leaves.
const OTHERS: [&str; 4] = ["Elevator", "BoatBuildingStation", "BatteringRamHead", "SmallRamp"];

fn toggles(world: &World, e: Entity) -> Option<(u32, &[FlagToggle])> {
    let id = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    let c = &world.get_resource::<crate::truth::Prefabs>()?.get(id)?.components;
    let ours = !c.flag_toggles.is_empty() && c.root_body().is_none() && !OTHERS.iter().any(|t| ctx::is(world, e, t));
    ours.then_some((id, c.flag_toggles.as_slice()))
}

/// The solids of `e`'s prefab under its current flags; `None` for a prefab that switches none, or a library without them.
pub fn parts(world: &World, e: Entity, library: &ColliderLibrary) -> Option<Vec<Part>> {
    let (id, toggles) = toggles(world, e)?;
    let flags = flags::get(world, e);
    library.toggled(id, |path| set_active(toggles, flags, path))
}

/// port: EntityFlag_Toggle.OnSendNetworkUpdate — for the toggles that hold solids.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    let switched = |world: &World| {
        let (id, toggles) = toggles(world, e)?;
        let nodes = world.get_resource::<crate::physics::Physics>()?.library.toggled_nodes(id);
        Some(nodes.iter().any(|n| set_active(toggles, old, &n.path) != set_active(toggles, new, &n.path)))
    };
    if switched(world) == Some(true) {
        super::colliders::move_colliders(world, e);
    }
}
