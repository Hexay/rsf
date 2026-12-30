//! A shop's colliders: its `EntityFlag_Toggle` swaps the closed front for the open one with `Flags.On`.
//! TODO(exact): the rule is every prefab's (`ColliderLibrary::toggled`), only shops use it so far.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part};

use super::{CLASS, ctx};
use crate::base::flags::{self, ON};
use crate::truth::vehicle_parts::set_active;

/// The solids of `e`'s prefab under its current flags; `None` for no shop, or a library without its toggled parts.
pub fn parts(world: &World, e: Entity, library: &ColliderLibrary) -> Option<Vec<Part>> {
    if !world.contains_resource::<crate::truth::Prefabs>() || !ctx::is(world, e, CLASS) {
        return None;
    }
    let id = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    let toggles = &world.get_resource::<crate::truth::Prefabs>()?.get(id)?.components.flag_toggles;
    let flags = flags::get(world, e);
    library.toggled(id, |path| set_active(toggles, flags, path))
}

pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & ON != 0 && ctx::is(world, e, CLASS) {
        crate::entity::colliders::move_colliders(world, e);
    }
}
