//! Unsaved world pins no population of ours places, placed as vanilla's first snapshot of them:
//! entities alive when the window opened that its save left out (deep sea portals, door
//! barricades, sharks, snakes), and the parented descendants of unsaved pins (a dive site's crates and
//! buoy). They stand in for spawns before the window (`DeepSeaManager.SpawnEntrancePortals`,
//! spawn groups); none is saved, as vanilla's were not.

use bevy_ecs::prelude::*;

use crate::entity::{NetId, NetIndex};
use crate::gather::pins::{ChildPin, WorldPin};
use crate::truth::Prefabs;

/// Types placed from their snapshot when no population has them. Not the map markers: ours
/// spawns its own.
const ROOTS: &[&str] = &["DeepSeaPortal", "Barricade", "SimpleShark", "SnakeHazard"];
/// Placed pins whose recorded children are placed too: their spawn groups' (ours spawns none).
const HOSTS: &[&str] = &["DiveSite"];

fn is_a(world: &World, prefab: u32, types: &[&str]) -> bool {
    world.resource::<Prefabs>().get(prefab).is_some_and(|i| types.iter().any(|t| i.is(t)))
}

/// Whether `p` is placed here rather than by a population.
pub(super) fn is_root(world: &World, p: &WorldPin) -> bool {
    p.unsaved && !p.snapshot.is_empty() && is_a(world, p.prefab, ROOTS)
}

/// Whether the pins place a `type_name` root: then ours' boot must not spawn its own (a window's
/// entrance portals, `children::restored`).
pub fn seeds(world: &World, type_name: &str) -> bool {
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else { return false };
    pins.world.iter().any(|p| is_root(world, p) && is_a(world, p.prefab, &[type_name]))
}

/// Places root pin `p` from its snapshot; false when it is undecodable.
pub(super) fn place_root(world: &mut World, p: &WorldPin) -> bool {
    let Some(msg) = crate::npc::decode(&p.snapshot) else {
        tracing::warn!("pins: live {} snapshot undecodable", p.uid);
        return false;
    };
    let e = crate::entity::snapshot_spawn::spawn(world, p.uid, p.prefab, msg, None, true);
    crate::deep_sea_portals::adopt(world, e);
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
