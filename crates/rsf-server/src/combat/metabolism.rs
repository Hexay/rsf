//! The damage model's handle on `PlayerMetabolism` (`crate::metabolism`): bleeding from hits,
//! `pending_health` lost to damage, `SendChanges` after a hurt.

use bevy_ecs::prelude::*;

pub use crate::metabolism::Metabolism;
pub use crate::metabolism::reset;
pub use crate::metabolism::send::{save, send_changes};
pub use crate::metabolism::update::server_update;

/// port: MetabolismAttribute.Add on `bleeding`.
pub fn add_bleeding(world: &mut World, e: Entity, amount: f32) {
    crate::metabolism::get_mut(world, e).bleeding.add(amount);
}

/// `metabolism.bleeding.value = value`.
pub fn set_bleeding(world: &mut World, e: Entity, value: f32) {
    crate::metabolism::get_mut(world, e).bleeding.value = value;
}

/// port: MetabolismAttribute.Subtract on `pending_health`.
pub fn subtract_pending_health(world: &mut World, e: Entity, amount: f32) {
    crate::metabolism::get_mut(world, e)
        .pending_health
        .subtract(amount);
}
