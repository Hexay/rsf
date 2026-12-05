//! Unsaved world pins no population of ours places, placed as vanilla's first snapshot of them:
//! entities alive when the window opened that its save left out (deep sea portals, door
//! barricades, sharks, snakes, survey craters, pool table seats, collectables, the posed group
//! spawns of `spawn_group::pinned`), and the parented descendants of unsaved pins (a dive site's
//! crates and buoy). They stand in for spawns before the window
//! (`DeepSeaManager.SpawnEntrancePortals`, spawn groups, players' RPCs); none is saved, as
//! vanilla's were not.
//!
//! An explicit list, not every unsaved snapshot pin: the general rule (tried, fix-prewin-ents
//! 937c83ea7) made 20 of 21 targeted entries' send counts worse and 8 FAIL. The junkyard trucks
//! need their in-window spawns too: 4 of 8 moved the subscription budget (round 9i, research/snapqueue-handover.md).

use bevy_ecs::prelude::*;

use crate::entity::{NetId, NetIndex};
use crate::gather::pins::{ChildPin, WorldPin};
use crate::truth::Prefabs;

/// Types placed from their snapshot when no population has them. Not the map markers: ours
/// spawns its own. A pool table's seat is a player's (`Pooltable.MountPlayerAtTable`), left from
/// before the window.
const ROOTS: &[&str] = &["DeepSeaPortal", "Barricade", "SimpleShark", "SnakeHazard", "SurveyCrater", "PooltableMountable", "CollectibleEntity"];
/// The [`ROOTS`] types also placed at their in-window spawn (`at`), from its first snapshot: ours
/// runs no spawner of theirs under pins (door barricade respawns, `SnakeHazard`/shark spawners).
const IN_WINDOW: &[&str] = &["Barricade", "SimpleShark", "SnakeHazard"];
/// Placed pins whose recorded children are placed too: their spawn groups' (ours spawns none).
const HOSTS: &[&str] = &["DiveSite"];

fn is_a(world: &World, prefab: u32, types: &[&str]) -> bool {
    world.resource::<Prefabs>().get(prefab).is_some_and(|i| types.iter().any(|t| i.is(t)))
}

/// Whether `p` is placed here rather than by a population.
pub(super) fn is_root(world: &World, p: &WorldPin) -> bool {
    if p.snapshot.is_empty() {
        return false;
    }
    if p.at.is_some() {
        return is_a(world, p.prefab, IN_WINDOW);
    }
    p.unsaved && (is_a(world, p.prefab, ROOTS) || crate::spawn_group::pinned::posed(world, p.prefab))
}

/// Whether the pins place a `type_name` root: then ours' boot must not spawn its own (a window's
/// entrance portals, `children::restored`).
pub fn seeds(world: &World, type_name: &str) -> bool {
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else { return false };
    pins.world.iter().any(|p| is_root(world, p) && is_a(world, p.prefab, &[type_name]))
}

/// Places root pin `p` from its snapshot, under its parent when the snapshot names a loaded one
/// (a pool table's seat); false when it is undecodable.
pub(super) fn place_root(world: &mut World, p: &WorldPin) -> bool {
    let Some(msg) = crate::npc::decode(&p.snapshot) else {
        tracing::warn!("pins: live {} snapshot undecodable", p.uid);
        return false;
    };
    let parent = msg.parent.as_deref().map(|i| NetId(i.uid.0)).filter(|id| id.0 != 0);
    let parent = parent.and_then(|id| world.resource::<NetIndex>().0.get(&id).copied());
    let e = crate::entity::snapshot_spawn::spawn(world, p.uid, p.prefab, msg, parent, true);
    crate::deep_sea_portals::adopt(world, e);
    crate::vehicle::crane_params::server_init(world, e);
    if crate::spawn_group::pinned::posed(world, p.prefab) && !crate::spawn_group::members::adopt(world, e, p.prefab, p.pose().0) {
        tracing::warn!("pins: live {} joins no spawn group", p.uid);
    }
    true
}

/// After `p` was placed: its recorded descendants, parents first, when it hosts them.
pub(super) fn place_children(world: &mut World, p: &WorldPin) -> usize {
    if p.children.is_empty() || !(is_root(world, p) || is_a(world, p.prefab, HOSTS)) {
        return 0;
    }
    place_all(world, &p.children)
}

/// Unsaved children under their loaded parents (`SpawnPins::hosted`: a saved junk pile's), as
/// vanilla's first snapshot of each; how many were placed.
pub(super) fn place_all(world: &mut World, children: &[ChildPin]) -> usize {
    let mut placed = 0;
    for c in children {
        let index = &world.resource::<NetIndex>().0;
        let Some(parent) = index.get(&NetId(c.parent)).copied() else { continue };
        if index.contains_key(&NetId(c.uid)) {
            continue;
        }
        let Some(msg) = crate::npc::decode(&c.snapshot) else { continue };
        let e = crate::entity::snapshot_spawn::spawn(world, c.uid, c.prefab, msg, Some(parent), true);
        world.entity_mut(e).insert(crate::children::SpawnedBy(parent));
        placed += 1;
    }
    placed
}
