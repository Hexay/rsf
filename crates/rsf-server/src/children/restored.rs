//! What the restored records' `ServerInit` and `PostServerLoad` make at boot that the save cannot
//! carry, in vanilla's order (SaveRestore.Load spawns the records in file = net id order, then
//! runs each one's PostServerLoad): shopkeepers' kits, map markers, the deep sea's portals, then
//! hackable crates' markers. Other unsaved children (monument spawn groups) come from their
//! own systems. TODO: modular cars' chassis items (PreServerLoad), `GiveUIDs` containers and
//! `ModuleEntityAdded` module items.

use bevy_ecs::prelude::*;

use super::spawn::spawn_filtered;
use super::templates::{ChildDef, ChildTemplates};
use crate::entity::{NetIds, Networkable};
use crate::truth::Prefabs;

fn kept(d: &ChildDef) -> bool {
    !d.skip && !d.saved && d.marker
}

fn has_kept(world: &World, prefab: u32) -> bool {
    world.get_resource::<ChildTemplates>().and_then(|t| t.get(prefab)).is_some_and(|d| d.iter().any(kept))
}

#[crate::probe::hit]
/// port: SaveRestore.Load's boot spawns of the restored records (see the module doc).
pub fn spawn_for_restored(world: &mut World) {
    let mut roots: Vec<(u64, Entity, u32)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e, n.prefab_id)).collect();
    roots.sort_unstable();
    let is = |world: &World, prefab: u32, t: &str| world.resource::<Prefabs>().get(prefab).is_some_and(|i| i.is(t));
    let spawn_all = |world: &mut World| {
        let mut post_load = Vec::new();
        for &(_, root, prefab) in &roots {
            if is(world, prefab, "NPCShopKeeper") {
                crate::spawn_group::restored_kit(world, root, prefab);
            }
            if is(world, prefab, "HackableLockedCrate") {
                post_load.push(root);
            } else if has_kept(world, prefab) {
                spawn_filtered(world, root, kept);
            }
            if is(world, prefab, "DeepSeaManager") {
                crate::deep_sea_portals::spawn_entrance_portals(world);
            }
        }
        for root in post_load {
            spawn_filtered(world, root, kept);
        }
    };
    // A window's live save: vanilla made these before the window opened (`uid_base`).
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.uid_base.is_some()) {
        NetIds::aside(world, spawn_all);
    } else {
        spawn_all(world);
    }
}
