//! `Rigidbody.IsSleeping` of a dropped body.

use bevy_ecs::prelude::*;

/// `Rigidbody.IsSleeping`: no moving body left (ours drops an item's once asleep).
/// TODO(exact): treats a saved body PhysX hasn't adopted yet (`physx::bodies::adopt_saved`, which adopts it awake) as asleep.
pub fn is_sleeping(world: &World, e: Entity) -> bool {
    #[cfg(feature = "physx")]
    if let Some(b) = world.get::<super::physx::PhysxBody>(e) {
        return matches!(b, super::physx::PhysxBody::Live { asleep: true, .. });
    }
    world.get::<super::ItemBody>(e).is_none()
}
