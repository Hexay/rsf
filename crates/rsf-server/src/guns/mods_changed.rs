//! `BaseProjectile`'s magazine following its mods: DelayedModSetup hooks the gun's contents 0.1 s
//! after ServerInit, each change then runs DelayedModsChanged 0.1 s later.

use bevy_ecs::prelude::*;

use super::magazine::{is_projectile, set_ammo_count, weapon_fields};
use super::reload::ReloadState;
use crate::entity::held::Held;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::invoke_lockstep::{invoke, on_handler};
use crate::entity::{Networkable, Transform, held_port};
use crate::guns::magazine::Magazine;
use crate::item::{Item, ItemContainer};
use crate::item::contents::created_capacity;
use crate::item::gate::Gate;
use crate::item::moves::{MAIN, MoveOpts, Moving};
use crate::loot::{LootInventory, nested};
use crate::math::Vec3;
use crate::sim::SimTime;
use crate::truth::ItemDefinitions;

pub const SETUP: &str = "BaseProjectile.DelayedModSetup";
pub const CHANGED: &str = "BaseProjectile.DelayedModsChanged";

/// port: BaseProjectile.ServerInit's `Invoke(DelayedModSetup, 0.1)` (after `magazine::server_init`).
#[crate::probe::hit]
pub fn invoke_delayed_mod_setup(world: &mut World, weapon: Entity) {
    if !is_projectile(world, weapon) {
        return;
    }
    if on_handler(world) {
        return invoke_randomized(world, weapon, SETUP, 0.1, -1.0, 0.0);
    }
    // gotcha: a time, not a scheduled Invoke, whose component would move every gun's archetype (send order)
    let due = world.resource::<SimTime>().seconds() + 0.1;
    if let Some(mut s) = world.get_mut::<ReloadState>(weapon) {
        s.mods_hook_at = due;
    }
}

/// In a running vanilla's snapshot (`live`) the hook is long made; a gun loaded from a save hooks
/// like a new one, empty or not.
pub fn post_load(world: &mut World, weapon: Entity, live: bool) {
    if let Some(mut s) = world.get_mut::<ReloadState>(weapon) {
        s.mods_hooked = live;
    }
}

/// port: BaseProjectile.DelayedModSetup — hooks the contents of `GetCachedItem()`, which is set by then.
#[crate::probe::hit]
pub fn delayed_mod_setup(world: &mut World, weapon: Entity) {
    if world.get::<ReloadState>(weapon).is_some_and(|s| !s.mods_hooked)
        && has_contents(world, weapon)
        && let Some(mut s) = world.get_mut::<ReloadState>(weapon)
    {
        s.mods_hooked = true;
    }
}

/// `GetCachedItem()?.contents != null`; a weapon of no item (an NPC's launcher) has none.
/// TODO(exact): for an item in no known container (`box_of`), what `ItemModContainer.OnItemCreated` gives its kind.
fn has_contents(world: &mut World, weapon: Entity) -> bool {
    if let Some(i) = held_port::get_owner_item(world, weapon) {
        return i.contents.is_some();
    }
    let uid = world.get::<Held>(weapon).map_or(0, |h| h.item_uid);
    if uid == 0 {
        return false;
    }
    let item = box_of(world, uid).and_then(|b| find_in(&world.get::<LootInventory>(b)?.0, uid));
    item.map_or_else(|| created_with_contents(world, weapon), |i| i.contents.is_some())
}

fn created_with_contents(world: &World, weapon: Entity) -> bool {
    let prefab = world.get::<Networkable>(weapon).map(|n| n.prefab_id);
    let mut defs = world.resource::<ItemDefinitions>().iter().filter(|d| prefab.is_some() && d.held_entity == prefab);
    defs.any(|d| d.container.as_deref().and_then(created_capacity).is_some())
}

/// port: BaseProjectile.ModsChanged — the hook's `Invoke(DelayedModsChanged, 0.1)`.
#[crate::probe::hit]
pub fn mods_changed(world: &mut World, weapon: Entity) {
    let now = world.resource::<SimTime>().seconds();
    if world.get::<ReloadState>(weapon).is_some_and(|s| now >= s.mods_hook_at) {
        delayed_mod_setup(world, weapon);
    }
    if world.get::<ReloadState>(weapon).is_some_and(|s| s.mods_hooked) && is_projectile(world, weapon) {
        invoke(world, weapon, Invoke::DelayedModsChanged, 0.1);
    }
}

/// port: BaseProjectile.DelayedModsChanged — the mods' capacity; more rounds than that come out as
/// one item.
#[crate::probe::hit]
pub fn delayed_mods_changed(world: &mut World, weapon: Entity) {
    let Some(built_in) = weapon_fields(world, weapon).map(|f| f.magazine.built_in_size) else { return };
    let capacity = crate::math::mathf::ceil_to_int(super::attachments::magazine_capacity(world, weapon) * built_in as f32);
    let Some(m) = world.get::<Magazine>(weapon).copied().filter(|m| m.capacity != capacity) else { return };
    if m.contents > 0 && m.contents > capacity {
        unload(world, weapon, m.ammo_type, m.contents);
    }
    if let Some(mut m) = world.get_mut::<Magazine>(weapon) {
        m.capacity = capacity;
    }
    crate::entity::network::send_network_update(world, weapon);
}

/// The rounds into the owner's main container, else the one the gun lies in; else dropped.
fn unload(world: &mut World, weapon: Entity, ammo: i32, amount: i32) {
    let owner = held_port::get_owner_player(world, weapon);
    let uid = world.get::<Held>(weapon).map_or(0, |h| h.item_uid);
    let within = if owner.is_none() { box_of(world, uid) } else { None };
    set_ammo_count(world, weapon, 0);
    if let Some((_, h)) = within.and_then(|b| Some((b, world.get_mut::<LootInventory>(b)?)))
        && let Some(c) = nested::holder_mut(&mut h.into_inner().0, uid)
        && let Some(i) = c.find(uid)
    {
        c.items[i].ammo_count = 1;
        c.dirty = true;
    }
    if owner.is_none() && within.is_none() {
        return;
    }
    let Some(item) = crate::item_create::create(world, ammo, amount) else { return };
    let rest = match (owner, within) {
        (Some(p), _) => into_main(world, p, item),
        (None, Some(b)) => into_box(world, b, uid, item),
        (None, None) => None,
    };
    let Some(rest) = rest else { return };
    // TODO(exact): a held gun's own position is its hand bone's; a nested container has no entityOwner
    let at = owner.or(within).and_then(|e| world.get::<Transform>(e)).map_or(Vec3::ZERO, |t| t.position);
    let up = if within.is_some() { 0.25 } else { 0.0 };
    let velocity = rsf_physics::v3(0.0, 5.0, 0.0);
    crate::entity::world_item::drop_moving(world, rest, Vec3::new(at.x, at.y + up, at.z), velocity);
}

fn into_main(world: &mut World, player: Entity, item: Item) -> Option<Item> {
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return Some(item) };
        inv.containers.move_to_container(&defs, Moving::Loose(item), MAIN, -1, MoveOpts::default()).err()
    })
}

fn into_box(world: &mut World, src: Entity, gun: u64, mut item: Item) -> Option<Item> {
    world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut l = world.get_mut::<LootInventory>(src)?;
        let c = nested::holder_mut(&mut l.0, gun)?;
        if c.can_accept_item(&defs, &item, -1) {
            item.amount -= crate::loot::deposit::place(&defs, c, item.clone(), -1, &mut Gate::open());
            // TODO(exact): split at `maxStackSize`, the piece is a new item; the rest of a loose one is lost in vanilla too.
            if c.find(item.uid).is_some() {
                return None;
            }
        }
        (item.amount > 0).then_some(item)
    })
}

/// The entity whose container (or one nested in it) holds the item `uid`.
/// TODO(exact): not a corpse's or a horse's.
fn box_of(world: &mut World, uid: u64) -> Option<Entity> {
    let mut q = world.query_filtered::<(Entity, &LootInventory), With<Networkable>>();
    q.iter(world).find(|(_, l)| find_in(&l.0, uid).is_some()).map(|(e, _)| e)
}

fn find_in(c: &ItemContainer, uid: u64) -> Option<&Item> {
    let nested = || c.items.iter().filter_map(|i| i.contents.as_deref()).find_map(|c| find_in(c, uid));
    c.find(uid).map(|i| &c.items[i]).or_else(nested)
}
