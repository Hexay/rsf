//! The elevator prefab's two server-side `EntityFlag_Toggle`s on its colliders (prefab dump:
//! `rsf-assets-scan --prefab assets/prefabs/deployable/elevator/elevator.prefab`):
//! `elevator_shaft_top` (pulleys, motor, the top cap across the shaft) is active only on the top
//! floor (Reserved1), and `lift_shaft_section`'s MeshCollider is disabled while Busy.

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::library::{Part, PartShape};
use rsf_physics::{Vec3, v3};

use crate::base::flags::{BUSY, RESERVED1};
use crate::deployable::ctx;

/// `elevator_shaft_top`'s local position: the first chain link of every part under it.
const SHAFT_TOP: Vec3 = v3(0.0, -0.1, 0.0);

/// `lift_shaft_section`'s MeshCollider: the only Deployed mesh two links below the root.
fn is_section_mesh(p: &Part) -> bool {
    p.layer == layer::DEPLOYED && p.chain.len() == 2 && matches!(p.shape, PartShape::Mesh { .. })
}

/// port: EntityFlag_Toggle.DoUpdate for an elevator floor's colliders: which prefab parts are
/// active under its current flags. `None` for any other entity.
#[crate::probe::hit]
pub fn keep(world: &World, e: Entity) -> Option<impl Fn(&Part) -> bool + use<>> {
    if !world.contains_resource::<crate::truth::Prefabs>() || !super::is(world, e) {
        return None;
    }
    let (top, busy) = (ctx::has(world, e, RESERVED1), ctx::has(world, e, BUSY));
    Some(move |p: &Part| {
        if p.chain.first().is_some_and(|t| t.position == SHAFT_TOP) {
            top
        } else if is_section_mesh(p) {
            !busy
        } else {
            true
        }
    })
}

/// A floor's toggled flag changed: its colliders are rebuilt under the new flags.
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if (old ^ new) & (RESERVED1 | BUSY) != 0 {
        crate::entity::colliders::move_colliders(world, e);
    }
}
