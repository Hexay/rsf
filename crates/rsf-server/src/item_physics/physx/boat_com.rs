//! A floating boat's centre of mass assigned anew.

use bevy_ecs::prelude::*;

use super::PhysxBody;

/// `rigidBody.centerOfMass = …` on `e`'s live body, as [`super::boat::held`] has it now: a mass update about it.
pub fn assign(world: &mut World, e: Entity) {
    let (Some(rb), Some(&PhysxBody::Live { id, .. })) = (super::boat::held(world, e), world.get::<PhysxBody>(e)) else { return };
    if let (Some(com), Some(mut s)) = (rb.com, world.get_non_send_mut::<super::Scene>()) {
        s.world.unity_set_mass_about(id, rb.mass, com);
    }
}
