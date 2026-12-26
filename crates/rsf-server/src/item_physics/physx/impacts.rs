//! `PhysicsEffects` (`effects`) of a world item PhysX moves: each touch its body reports is an `OnCollisionEnter`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physx::reports::{Actor, Report};

use super::PhysxBody;
use crate::entity::Transform;
use crate::entity::world_item::WorldItem;
use crate::item_physics::effects::{PhysicsEffects, broadcast, on_collision_enter};

/// The reports of the step ending at `now`, in PhysX's order; actor 0's script hears a pair first.
pub(super) fn on_reports(world: &mut World, reports: &[Report], now: f32) {
    if reports.is_empty() {
        return;
    }
    let items: HashMap<u32, Entity> = world
        .query_filtered::<(Entity, &PhysxBody), (With<WorldItem>, With<PhysicsEffects>)>()
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } => Some((id, e)),
            _ => None,
        })
        .collect();
    for r in reports {
        for side in [r.a.0, r.b.0] {
            let Actor::Dynamic(id) = side else { continue };
            let Some(&e) = items.get(&id) else { continue };
            let Some(at) = world.get::<Transform>(e).map(|t| t.position.into()) else { continue };
            let [x, y, z] = r.relative_velocity;
            let arg = world.get_mut::<PhysicsEffects>(e).and_then(|mut fx| on_collision_enter(&mut fx, now, rsf_physics::v3(x, y, z), at));
            if let Some(arg) = arg {
                broadcast(world, e, &arg);
            }
        }
    }
}
