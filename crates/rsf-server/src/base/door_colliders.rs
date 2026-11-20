//! A door's colliders from the bake's `.door` sidecar (`rsf_physics::library::DoorGroups`):
//! closed-root parts active iff neither Open nor Busy, busy-root parts iff Busy, the rest always;
//! moving parts at their end state's chain (the animator's, snapped: truth `doorposes.json`).
//! Doors without an entry keep `door_model::on_flags_changed`'s all-or-nothing leaves.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, DoorGroups, DoorState, Part};

use super::flags::{self, BUSY, OPEN, RESERVED1};
use crate::entity::Networkable;

fn groups<'l>(world: &World, e: Entity, lib: &'l ColliderLibrary) -> Option<&'l DoorGroups> {
    lib.door_groups(world.get::<Networkable>(e)?.prefab_id)
}

pub fn has_groups(world: &World, e: Entity) -> bool {
    world.get_resource::<crate::physics::Physics>().is_some_and(|p| groups(world, e, &p.library).is_some())
}

/// Whether the change from `old` to `new` can change a door's colliders.
pub fn state_changed(old: i32, new: i32) -> bool {
    (old ^ new) & (OPEN | BUSY | RESERVED1) != 0
}

/// The end state the leaves are posed at: `Door.ReverseOpen` (Reserved1) only for a door with
/// reverse poses. TODO: while Busy vanilla's animator sweeps the leaves; ours holds the target.
fn pose_state(g: &DoorGroups, flags: i32) -> DoorState {
    if flags & OPEN == 0 {
        DoorState::Closed
    } else if flags & RESERVED1 != 0 && g.poses.iter().any(|p| p.state == DoorState::Reverse) {
        DoorState::Reverse
    } else {
        DoorState::Open
    }
}

/// port: Door.UpdateColliderStates
/// port: Door.UpdateBusyColliderState
/// port: Door.UpdateClosedColliderState — the parts `e` has now, posed; `None` for a door without
/// a sidecar entry.
#[crate::probe::hit(vector = skip("GameObject.SetActive: collider state, not entity state"))]
pub fn parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<Part>> {
    Some(indexed_parts(world, e, lib)?.into_iter().map(|(_, p)| p).collect())
}

/// [`parts`] with each part's index into the prefab's.
pub fn indexed_parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<(u32, Part)>> {
    let g = groups(world, e, lib)?;
    let all = lib.prefab(world.get::<Networkable>(e)?.prefab_id).unwrap_or_default();
    let f = flags::get(world, e);
    let (busy, closed, state) = (f & BUSY != 0, f & (OPEN | BUSY) == 0, pose_state(g, f));
    let active = |i: u32| (closed || !g.closed.contains(&i)) && (busy || !g.busy.contains(&i));
    let posed = |i: u32, p: &Part| match g.pose(i, state) {
        Some(chain) => Part { chain: chain.to_vec(), ..p.clone() },
        None => p.clone(),
    };
    Some(all.iter().enumerate().filter(|(i, _)| active(*i as u32)).map(|(i, p)| (i as u32, posed(i as u32, p))).collect())
}
