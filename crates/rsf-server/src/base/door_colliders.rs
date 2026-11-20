//! A door's colliders from the bake's `.door` sidecar (`rsf_physics::library::DoorGroups`):
//! closed-root parts active iff neither Open nor Busy, busy-root parts iff Busy, the rest always;
//! moving parts at their end state's chain (the animator's, snapped: truth `doorposes.json`).
//! Doors without an entry keep `door_model::on_flags_changed`'s all-or-nothing leaves.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, DoorGroups, DoorState, Part};

use super::door_model::DoorState as Model;
use super::flags::{self, BUSY, OPEN, RESERVED1};
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;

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

/// `Door.navGateCacheByPrefab`: a miss iff no other door of `e`'s prefab has run ServerInit
/// (`InitializeNavGate`: the first instance's `CaptureLeafRestSlabs` drives the animator).
/// Gotcha: derived from the live doors, not kept (a resource or component reorders queries);
/// differs only after a door of the prefab was destroyed, and restored doors all init at load.
fn nav_gate_miss(world: &mut World, e: Entity, prefab: u32) -> bool {
    with_query::<(Entity, &Networkable), With<Model>, _>(world, |q, w| !q.iter(w).any(|(o, n)| o != e && n.prefab_id == prefab))
}

/// port: Door.ServerInit → InitializeNavGate (cache hit or miss) → PostServerLoad's
/// UpdateAnimationParameters(init: true) — which pose the animator leaves a door in; `restored`: from a save.
#[crate::probe::hit(vector = skip("Animator pose bookkeeping: collider state, not entity state"))]
pub fn server_init(world: &mut World, e: Entity, restored: bool) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    // a live window's save: its doors were animated live, no PostServerLoad snap
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    let leaves = (restored && !live && flags::get(world, e) & OPEN != 0)
        .then(|| if nav_gate_miss(world, e, prefab) { DoorState::LoadedFirst } else { DoorState::LoadedCached });
    set_leaves(world, e, leaves);
    if world.get::<crate::entity::colliders::EntityColliders>(e).is_some() && has_groups(world, e) {
        crate::entity::colliders::rebuild_colliders(world, e);
    }
}

/// The leaves' pose when it isn't their flags' end state: a door restored Open sits where
/// `PostServerLoad`'s snap left it after the nav-gate measure (truth `loadedFirst`/`loadedCached`).
fn set_leaves(world: &mut World, e: Entity, leaves: Option<DoorState>) {
    if let Some(mut s) = world.get_mut::<Model>(e) {
        s.leaves = leaves;
    }
}

/// A flag change animates the leaves to the flags' end state (`OnFlagsChanged`).
pub fn animated(world: &mut World, e: Entity) {
    set_leaves(world, e, None);
}

/// The state the leaves are posed at: a restored door's load pose (`set_leaves`) where the bake
/// has one, else the flags' end state (`Door.ReverseOpen` = Reserved1 only for a door with reverse
/// poses). TODO: while Busy vanilla's animator sweeps the leaves; ours holds the target.
fn pose_state(g: &DoorGroups, flags: i32, leaves: Option<DoorState>) -> DoorState {
    if let Some(s) = leaves {
        return s;
    }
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

/// `bone`'s pose in the root's space as the animator leaves it: the posed chain of a part on it
/// (`.bone`'s bone = the collider's own GameObject); `None` while no part on it is posed (rest pose).
pub fn bone_pose(world: &World, e: Entity, lib: &ColliderLibrary, bone: u32) -> Option<(rsf_physics::Vec3, rsf_physics::Quat)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let g = lib.door_groups(id)?;
    let state = pose_state(g, flags::get(world, e), world.get::<Model>(e).and_then(|s| s.leaves));
    let chain = lib.bones(id)?.parts.iter().filter(|(_, b)| *b == bone).find_map(|&(i, _)| g.pose(i, state))?;
    Some(rsf_physics::library::Trs::chain_pose(chain))
}

/// [`parts`] with each part's index into the prefab's.
pub fn indexed_parts(world: &World, e: Entity, lib: &ColliderLibrary) -> Option<Vec<(u32, Part)>> {
    let g = groups(world, e, lib)?;
    let all = lib.prefab(world.get::<Networkable>(e)?.prefab_id).unwrap_or_default();
    let f = flags::get(world, e);
    let leaves = world.get::<Model>(e).and_then(|s| s.leaves);
    let (busy, closed, state) = (f & BUSY != 0, f & (OPEN | BUSY) == 0, pose_state(g, f, leaves));
    let active = |i: u32| (closed || !g.closed.contains(&i)) && (busy || !g.busy.contains(&i));
    let posed = |i: u32, p: &Part| match g.pose(i, state) {
        Some(chain) => Part { chain: chain.to_vec(), ..p.clone() },
        None => p.clone(),
    };
    Some(all.iter().enumerate().filter(|(i, _)| active(*i as u32)).map(|(i, p)| (i as u32, posed(i as u32, p))).collect())
}
