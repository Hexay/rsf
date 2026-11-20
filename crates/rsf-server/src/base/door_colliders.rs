//! A door's collider groups (`rsf_physics::library::DoorGroups`, the bake's `.door` sidecar):
//! closed-root parts active iff neither Open nor Busy, busy-root parts iff Busy, the rest always.
//! Doors without groups keep `door_model::on_flags_changed`'s all-or-nothing leaves.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part};

use super::flags::{self, BUSY, OPEN};
use crate::entity::Networkable;

fn groups<'l>(world: &World, e: Entity, lib: &'l ColliderLibrary) -> Option<&'l rsf_physics::library::DoorGroups> {
    lib.door_groups(world.get::<Networkable>(e)?.prefab_id)
}

pub fn has_groups(world: &World, e: Entity) -> bool {
    world.get_resource::<crate::physics::Physics>().is_some_and(|p| groups(world, e, &p.library).is_some())
}

/// Whether the change from `old` to `new` flips a group's active state.
pub fn groups_changed(old: i32, new: i32) -> bool {
    let closed = |f: i32| f & (OPEN | BUSY) == 0;
    closed(old) != closed(new) || (old ^ new) & BUSY != 0
}

/// port: Door.UpdateColliderStates
/// port: Door.UpdateBusyColliderState
/// port: Door.UpdateClosedColliderState — the parts `e` has now; `None` for a door without groups.
#[crate::probe::hit(vector = skip("GameObject.SetActive: collider state, not entity state"))]
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    let g = groups(world, e, lib)?;
    let all = lib.prefab(world.get::<Networkable>(e)?.prefab_id).unwrap_or_default();
    let (busy, closed) = (flags::has(world, e, BUSY), !flags::has(world, e, OPEN) && !flags::has(world, e, BUSY));
    let active = |i: u32| (closed || !g.closed.contains(&i)) && (busy || !g.busy.contains(&i));
    Some(all.iter().enumerate().filter(|(i, _)| active(*i as u32)).map(|(_, p)| p.clone()).collect())
}
