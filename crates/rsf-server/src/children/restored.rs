//! What the restored records' `ServerInit` and `PostServerLoad` make at boot that the save cannot
//! carry, in vanilla's order. SaveRestore.Load spawns the records in file = net id order, each one's
//! `ServerInit` making its children before the next record (shopkeepers' kits, map markers, quarry
//! child prefabs, the deep sea's portals); then each one's PostServerLoad: modular cars' `GiveUIDs`
//! and hackable crates' markers, then the cars' module items (their modules' `ModuleEntityAdded`
//! invokes). Other unsaved children (monument spawn groups) come from their own systems.

use bevy_ecs::prelude::*;

use super::spawn::spawn_filtered;
use super::templates::{ChildDef, ChildTemplates};
use crate::entity::{NetIds, Networkable};
use crate::gather::pins::SpawnPins;
use crate::truth::Prefabs;

fn kept(d: &ChildDef) -> bool {
    !d.skip && !d.saved && d.marker
}

fn has_kept(world: &World, prefab: u32) -> bool {
    world.get_resource::<ChildTemplates>().and_then(|t| t.get(prefab)).is_some_and(|d| d.iter().any(kept))
}

fn is(world: &World, prefab: u32, t: &str) -> bool {
    world.resource::<Prefabs>().get(prefab).is_some_and(|i| i.is(t))
}

/// A replay window's pins (its live save, a `uid_base`, pinned world spawns) place the boot's
/// children apart; a boot otherwise makes them inside `lifecycle::init_restored`'s record loop.
pub fn inline_boot(world: &World) -> bool {
    world.get_resource::<SpawnPins>().is_none_or(inline_pins)
}

/// [`inline_boot`] for pins not yet inserted (`Sim::new`).
pub fn inline_pins(p: &SpawnPins) -> bool {
    !(p.pins_world() || p.live_save || p.uid_base.is_some())
}

/// A window's live save: vanilla booted long before, so what boot makes (and the save cannot
/// carry) took its ids then; markers keep the window's ids unless it pins `uid_base`.
fn boot_only(world: &mut World, f: &dyn Fn(&mut World)) {
    let aside = world.get_resource::<SpawnPins>().is_some_and(|p| p.live_save && p.uid_base.is_none());
    if aside { NetIds::aside(world, f) } else { f(world) }
}

/// SaveRestore.Load's per-record `Spawn`: the children `root`'s `ServerInit` makes.
pub fn server_init_children(world: &mut World, root: Entity) {
    let Some(prefab) = world.get::<Networkable>(root).map(|n| n.prefab_id) else { return };
    if is(world, prefab, "NPCShopKeeper") {
        boot_only(world, &|w| crate::spawn_group::restored_kit(w, root, prefab));
        crate::npc::shopkeeper::server_init_greeting(world, root);
    }
    if is(world, prefab, "MiningQuarry") {
        // port: MiningQuarry.ServerInit's SpawnChildEntities, then its Load.
        boot_only(world, &|w| {
            spawn_filtered(w, root, |d| !d.skip && !d.saved);
            crate::deployable::quarry::children_spawned(w, root);
        });
    } else if !is(world, prefab, "HackableLockedCrate") && has_kept(world, prefab) {
        spawn_filtered(world, root, kept);
    }
    if is(world, prefab, "DeepSeaManager") && !crate::populate::pin_live::seeds(world, "DeepSeaPortal") {
        boot_only(world, &crate::deep_sea_portals::spawn_entrance_portals);
    }
}

/// SaveRestore.Load's PostServerLoad half for `roots` (net id order).
fn post_load_children(world: &mut World, roots: &[Entity]) {
    for &root in roots {
        let Some(prefab) = world.get::<Networkable>(root).map(|n| n.prefab_id) else { continue };
        if is(world, prefab, "BaseModularVehicle") {
            boot_only(world, &|w| crate::vehicle::modular_load::post_server_load(w, root));
        } else if is(world, prefab, "HackableLockedCrate") {
            spawn_filtered(world, root, kept);
        }
        // BaseNetworkable.PostServerLoad's SendOnSendNetworkUpdate
        crate::vehicle::car_body_detach::on_send_network_update(world, root);
    }
    boot_only(world, &crate::vehicle::modular_load::modules_added);
}

fn sorted(world: &World, records: &[Entity]) -> Vec<Entity> {
    let mut roots: Vec<(u64, Entity)> = records.iter().filter_map(|&e| world.get::<Networkable>(e).map(|n| (n.id.0, e))).collect();
    roots.sort_unstable();
    roots.into_iter().map(|(_, e)| e).collect()
}

#[crate::probe::hit]
/// port: SaveRestore.Load's boot spawns of the restored records (see the module doc); an
/// [`inline_boot`] made the `ServerInit` half in `init_restored` already.
pub fn spawn_for_restored(world: &mut World) {
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Networkable>>().iter(world).collect();
    if inline_boot(world) {
        let roots = sorted(world, &all);
        post_load_children(world, &roots);
    } else {
        spawn_for_records(world, &all);
    }
}

/// [`spawn_for_restored`] for `records` only (`persist::load::spawn_records`), both halves.
pub fn spawn_for_records(world: &mut World, records: &[Entity]) {
    let roots = sorted(world, records);
    let spawn_all = |world: &mut World| {
        for &root in &roots {
            super::links::spawned_first(world, root, |w| server_init_children(w, root));
        }
        post_load_children(world, &roots);
    };
    if world.get_resource::<SpawnPins>().is_some_and(|p| p.uid_base.is_some()) {
        NetIds::aside(world, spawn_all);
    } else {
        spawn_all(world);
    }
}
