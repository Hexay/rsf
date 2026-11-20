//! What the restored records' `ServerInit` and `PostServerLoad` make at boot that the save cannot
//! carry, in vanilla's order (SaveRestore.Load spawns the records in file = net id order, then
//! runs each one's PostServerLoad): shopkeepers' kits, map markers, the deep sea's portals, then
//! modular cars' `GiveUIDs` and hackable crates' markers, then the cars' module items (their
//! modules' `ModuleEntityAdded` invokes). Other unsaved children (monument spawn groups) come
//! from their own systems.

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
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Networkable>>().iter(world).collect();
    spawn_for_records(world, &all);
}

/// [`spawn_for_restored`] for `records` only (`persist::load::spawn_records`).
pub fn spawn_for_records(world: &mut World, records: &[Entity]) {
    let mut roots: Vec<(u64, Entity, u32)> = records.iter().filter_map(|&e| world.get::<Networkable>(e).map(|n| (n.id.0, e, n.prefab_id))).collect();
    roots.sort_unstable();
    let is = |world: &World, prefab: u32, t: &str| world.resource::<Prefabs>().get(prefab).is_some_and(|i| i.is(t));
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    let (uid_base, live_save) = pins.map_or((false, false), |p| (p.uid_base.is_some(), p.live_save));
    // A window's live save: vanilla booted long before, so what boot makes (and the save cannot
    // carry) took its ids then; markers keep the window's ids unless it pins `uid_base`.
    let boot_only = |world: &mut World, f: &dyn Fn(&mut World)| if live_save && !uid_base { NetIds::aside(world, f) } else { f(world) };
    let spawn_all = |world: &mut World| {
        let mut post_load = Vec::new();
        for &(_, root, prefab) in &roots {
            if is(world, prefab, "NPCShopKeeper") {
                boot_only(world, &|w| crate::spawn_group::restored_kit(w, root, prefab));
            }
            if is(world, prefab, "BaseModularVehicle") {
                post_load.push((root, prefab));
            }
            if is(world, prefab, "MiningQuarry") {
                // port: MiningQuarry.ServerInit's SpawnChildEntities, then its Load.
                boot_only(world, &|w| {
                    spawn_filtered(w, root, |d| !d.skip && !d.saved);
                    crate::deployable::quarry::children_spawned(w, root);
                });
            } else if is(world, prefab, "HackableLockedCrate") {
                post_load.push((root, prefab));
            } else if has_kept(world, prefab) {
                spawn_filtered(world, root, kept);
            }
            if is(world, prefab, "DeepSeaManager") && !crate::populate::pin_live::seeds(world, "DeepSeaPortal") {
                boot_only(world, &crate::deep_sea_portals::spawn_entrance_portals);
            }
        }
        for (root, prefab) in post_load {
            if is(world, prefab, "BaseModularVehicle") {
                boot_only(world, &|w| crate::vehicle::modular_load::post_server_load(w, root));
            } else {
                spawn_filtered(world, root, kept);
            }
        }
        boot_only(world, &crate::vehicle::modular_load::modules_added);
    };
    if uid_base {
        NetIds::aside(world, spawn_all);
    } else {
        spawn_all(world);
    }
}
