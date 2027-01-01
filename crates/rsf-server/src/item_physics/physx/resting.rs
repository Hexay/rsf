//! What the sleeping bodies touch. Vanilla steps its scene every fixed step, and there PhysX wakes
//! a body whose touching collider is removed or moves out of reach (`wakeOnLostTouch`; no script call does). Ours skips the
//! steps in which every body sleeps, so it asks these few entities whether they are still in place.

use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::prelude::*;

use super::{Scene, bodies, entity_actors};

/// Takes the bodies gone out of the scene; whether a sleeping one may wake: another body it may lie on was among them, or
/// an entity it touches changed.
pub(super) fn remove_gone_stirs(world: &mut World) -> bool {
    let count = |w: &World| w.get_non_send::<Scene>().map_or(0, |s| s.bodies.len());
    let before = count(world);
    if before == 0 {
        return false;
    }
    bodies::remove_gone(world);
    let left = count(world);
    left > 0 && (left < before || disturbed(world))
}

/// Whether an entity a sleeping body touches is gone, moved or has other colliders since the last step.
fn disturbed(world: &mut World) -> bool {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return false };
    if s.touched_at_rest.is_none() {
        let partners: Vec<_> = s.bodies.iter().flat_map(|&id| s.world.partners(id)).collect();
        s.touched_at_rest = Some(entity_actors::owners(&s.cells, &partners));
    }
    let Some(s) = world.get_non_send::<Scene>() else { return false };
    let touched: &EntityHashSet = s.touched_at_rest.as_ref().unwrap_or(const { &EntityHashSet::new() });
    touched.iter().any(|&e| !entity_actors::in_place(world, &s.cells, e))
}
