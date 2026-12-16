//! The attached gun: `UpdateAttachedWeapon` (slot 0's held entity re-parented onto the turret),
//! `Reload` from the turret's inventory, `UpdateTotalAmmo`, and `TargetTick`'s firing schedule;
//! the shot itself is `fire`. `OnItemAddedOrRemoved` is a poll of the inventory ([`watch`]).

use bevy_ecs::prelude::*;

use super::{Brain, schedule, time, with_brain};
use crate::guns::magazine::{Magazine, ammo_def, modify_ammo_count, set_ammo_count, weapon_fields};
use crate::item::container::Accept;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;
use crate::truth::projectile::WeaponFields;

/// `Flag_Equipped` (Reserved3), `Flag_ShowAlphaCover` (Reserved5).
const EQUIPPED: i32 = 0x200;
const ALPHA_COVER: i32 = 0x800;
const RELOAD_EFFECT: &str = "assets/prefabs/npc/autoturret/effects/reload.prefab";

/// port: AutoTurret.GetIdealSlot — a weapon to slot 0, ammunition to the first free slot past it.
#[crate::probe::hit]
pub fn ideal_slot(defs: &ItemDefinitions, inv: &crate::item::ItemContainer, item: &crate::item::Item) -> i32 {
    match defs.get(item.itemid).map(|d| d.category.as_str()) {
        Some("Weapon") => 0,
        Some("Ammunition") => (1..inv.capacity).find(|&i| !inv.slot_taken(i)).unwrap_or(-1),
        _ => -1,
    }
}

#[derive(Debug, Clone)]
pub struct Attached {
    pub weapon: Option<Entity>,
    /// `currentAmmoGravity` / `currentAmmoVelocity`.
    pub ammo_gravity: f32,
    pub ammo_velocity: f32,
    pub(super) burst_fired: i32,
    pub total_ammo_dirty: bool,
    pub next_ammo_check: f64,
    pub(super) out_of_ammo_update: bool,
    /// The inventory's items with held entities, as last seen.
    seen: Vec<u64>,
}

impl Default for Attached {
    fn default() -> Self {
        Self { weapon: None, ammo_gravity: 0.0, ammo_velocity: 0.0, burst_fired: 0, total_ammo_dirty: true, next_ammo_check: 0.0, out_of_ammo_update: false, seen: Vec::new() }
    }
}

/// port: AutoTurret.TryGetAttachedWeapon — the attached gun (a `BaseProjectile`), alive, with
/// its fields and magazine.
#[crate::probe::hit(vector = super::vector::try_get_attached_weapon)]
pub fn gun(world: &World, b: &Brain) -> Option<(Entity, WeaponFields, Magazine)> {
    let w = b.weapon.weapon.filter(|&w| world.get_entity(w).is_ok())?;
    Some((w, weapon_fields(world, w)?, *world.get::<Magazine>(w)?))
}

/// port: AutoTurret.OnItemAddedOrRemoved — an item with an entity came or went:
/// `UpdateAttachedWeapon` now if one is pending, and again in 0.5 s.
#[crate::probe::hit]
pub fn watch(world: &mut World, e: Entity) {
    let Some(now) = world.get::<LootInventory>(e).map(|c| c.0.items.iter().filter(|i| i.held_entity != 0).map(|i| i.uid).collect::<Vec<_>>()) else { return };
    let changed = with_brain(world, e, |_, b| std::mem::replace(&mut b.weapon.seen, now.clone()) != now).unwrap_or(false);
    if !changed {
        return;
    }
    if schedule::update_attached_weapon_pending(world, e) {
        update_attached_weapon(world, e);
    }
    schedule::invoke_update_attached_weapon(world, e);
}

/// Slot 0's held entity when it is a turret weapon (`TryAddWeaponToTurret`'s checks).
fn slot0_weapon(world: &World, e: Entity) -> Option<Entity> {
    let item = world.get::<LootInventory>(e)?.0.items.iter().find(|i| i.position == 0)?.clone();
    let def = world.resource::<ItemDefinitions>().get(item.itemid)?;
    if !matches!(def.category.as_str(), "Weapon" | "Fun") || item.held_entity == 0 {
        return None;
    }
    let w = *world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(item.held_entity))?;
    weapon_fields(world, w).filter(|f| f.usable_by_turret).map(|_| w)
}

/// port: AutoTurret.UpdateAttachedWeapon (`ITurretNotify`: `spin`) — the muzzle-aligned local
/// pose of `TryAddWeaponToTurret`, the gun's lights and generic visibility are not ported.
#[crate::probe::hit]
pub fn update_attached_weapon(world: &mut World, e: Entity) {
    let w = slot0_weapon(world, e);
    let large = w.and_then(|w| weapon_fields(world, w)).is_some_and(|f| f.large_turret_weapon);
    if let Some(w) = w {
        let bone = world.resource::<crate::truth::StringPool>().get("WeaponAttachmentPoint");
        crate::entity::held::attach_to_entity(world, w, e, bone);
    }
    // CanAcceptItem reads the attached gun live: Reload's unload goes through it
    match (w, super::brain(world, e).and_then(|b| b.weapon.weapon)) {
        (Some(w), _) => super::spin::notify(world, w, true),
        (None, Some(old)) => super::spin::notify(world, old, false),
        (None, None) => {}
    }
    let types = w.and_then(|w| world.get::<Magazine>(w)).map_or(0, |m| m.ammo_types);
    if let Some(mut c) = world.get_mut::<LootInventory>(e) {
        c.0.accept = Accept::Turret { ammo_types: types };
    }
    with_brain(world, e, |w2, b| {
        b.weapon.burst_fired = 0;
        b.weapon.weapon = w;
        if w.is_some() {
            b.weapon.total_ammo_dirty = true;
            reload(w2, e, b);
        }
    });
    if w.is_some() {
        update_total_ammo(world, e);
    }
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| {
            io.set_flag(id, EQUIPPED, w.is_some());
            io.set_flag(id, ALPHA_COVER, large);
        });
    }
}

/// `ItemContainer.FindAmmo` (+ `StripAmmoToType` unless ammo switching): (item uid, itemid, amount).
fn find_ammo(world: &World, e: Entity, f: &WeaponFields, m: &Magazine) -> Vec<(u64, i32, i32)> {
    let defs = world.resource::<ItemDefinitions>();
    let Some(c) = world.get::<LootInventory>(e) else { return Vec::new() };
    c.0.items
        .iter()
        .filter(|i| defs.get(i.itemid).and_then(|d| d.ammo.as_deref()).is_some_and(|a| a.is_ammo(m.ammo_types)))
        .filter(|i| f.magazine.allow_ammo_switching || m.ammo_type == 0 || i.itemid == m.ammo_type)
        .map(|i| (i.uid, i.itemid, i.amount))
        .collect()
}

/// port: BaseProjectile.GetTurretReloadDuration (no owner: `GetAvailableAmmo` is the contents)
#[crate::probe::hit]
fn turret_reload_duration(f: &WeaponFields, m: &Magazine) -> f32 {
    if f.turret_reload_duration_override != -1.0 {
        return f.turret_reload_duration_override;
    }
    let full = if f.fractional_reload {
        let n = (m.capacity - m.contents).min(m.contents);
        f.reload_start_duration + f.reload_end_duration + f.reload_fraction_duration * n as f32
    } else {
        f.reload_time
    };
    full * 0.5
}

/// port: AutoTurret.Reload — the magazine back into the inventory if it fits, then refilled
/// from the inventory's ammo; the ammo's flight for ballistic aim.
#[crate::probe::hit]
pub fn reload(world: &mut World, e: Entity, b: &mut Brain) {
    let Some((w, f, m)) = gun(world, b) else { return };
    b.weapon.burst_fired = 0;
    let now = f64::from(time(world));
    b.next_shot = b.next_shot.max(now + f64::from(turret_reload_duration(&f, &m).min(2.0)));
    if m.contents > 0 {
        let Some(c) = world.get::<LootInventory>(e).map(|c| c.0.clone()) else { return };
        let room = c.capacity as usize > c.items.len()
            || c.items.iter().filter(|i| i.itemid == m.ammo_type).map(|i| c.max_stackable(i) - i.amount).sum::<i32>() >= m.contents;
        if !room {
            return;
        }
        if let Some(item) = crate::item_create::create(world, m.ammo_type, m.contents)
            && let Some(mut c) = world.entity_mut(e).take::<LootInventory>()
        {
            let _ = crate::loot::move_to_gated(world, e, &mut c.0, item);
            world.entity_mut(e).insert(c);
        }
        set_ammo_count(world, w, 0);
    }
    refill(world, e, b, w, &f);
    if let Some(a) = world.get::<Magazine>(w).and_then(|m| ammo_def(world, m.ammo_type)) {
        // TODO: ServerProjectile ammo (rockets): its gravityModifier and speed
        b.weapon.ammo_gravity = 0.0;
        b.weapon.ammo_velocity = a.projectile_velocity + a.projectile_velocity_spread;
    }
    world.entity_mut(w).insert(crate::entity::NetworkDirty);
}

/// `Reload()` on `e`'s brain (PostServerLoad's).
pub fn reload_loaded(world: &mut World, e: Entity) {
    with_brain(world, e, |w, b| reload(w, e, b));
}

/// `totalAmmoDirty = v` (PostServerLoad's).
pub fn set_total_ammo_dirty(world: &mut World, e: Entity, v: bool) {
    if let Some(mut b) = world.get_mut::<Brain>(e) {
        b.weapon.total_ammo_dirty = v;
    }
}

/// `Reload`'s refill: the first ammo found sets the type, then its stacks fill the magazine.
fn refill(world: &mut World, e: Entity, b: &mut Brain, w: Entity, f: &WeaponFields) {
    let Some(&m) = world.get::<Magazine>(w) else { return };
    let ammos = find_ammo(world, e, f, &m);
    let Some(&(_, first, _)) = ammos.first() else { return };
    let bone = world.resource::<crate::truth::StringPool>().get("WeaponAttachmentPoint");
    let zero = rsf_physics::Vec3::ZERO;
    crate::combat::effects::run_on(world, RELOAD_EFFECT, e, bone, zero, zero, 0, 0);
    b.weapon.total_ammo_dirty = true;
    let mag = |world: &World| world.get::<Magazine>(w).copied().unwrap_or(m);
    if let Some(mut m) = world.get_mut::<Magazine>(w) {
        m.ammo_type = first;
    }
    for (uid, itemid, amount) in ammos {
        let m = mag(world);
        if m.contents >= m.capacity {
            break;
        }
        if itemid == m.ammo_type {
            let n = amount.min(m.capacity - m.contents);
            use_item(world, e, uid, n);
            modify_ammo_count(world, w, n);
        }
    }
}

/// `Item.UseItem` on the turret's stack.
fn use_item(world: &mut World, e: Entity, uid: u64, n: i32) {
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, n);
    let Some(mut c) = world.get_mut::<LootInventory>(e) else { return };
    let Some(i) = c.0.find(uid) else { return };
    let used_up = crate::item::take::use_item(&mut c.0.items[i], n);
    c.0.dirty = true;
    if used_up {
        c.0.remove(uid);
    }
}

/// port: AutoTurret.GetTotalAmmo
#[crate::probe::hit]
fn get_total_ammo(world: &World, e: Entity, b: &Brain) -> i32 {
    gun(world, b).map_or(0, |(_, f, m)| find_ammo(world, e, &f, &m).iter().map(|a| a.2).sum())
}

/// port: AutoTurret.UpdateTotalAmmo — mirrored on the IO node (its ammo outputs).
#[crate::probe::hit]
pub fn update_total_ammo(world: &mut World, e: Entity) {
    let Some(total) = world.get::<Brain>(e).map(|b| get_total_ammo(world, e, b)) else { return };
    let Some(id) = crate::io::node_id(world, e) else { return };
    crate::io::with_io(world, |io| rsf_io::turret::set_total_ammo(io, id, total));
}

pub fn total_ammo(world: &World, e: Entity) -> i32 {
    let Some(id) = crate::io::node_id(world, e) else { return 0 };
    match &world.resource::<crate::io::IoState>().io.nodes[&id].kind {
        rsf_io::kind::Kind::AutoTurret(t) => t.total_ammo,
        _ => 0,
    }
}

/// port: AutoTurret.EnsureReloaded
#[crate::probe::hit]
pub(super) fn ensure_reloaded(world: &mut World, e: Entity, b: &mut Brain, only_if_empty: bool) {
    let reserve = total_ammo(world, e) > 0;
    let clip = gun(world, b).is_some_and(|(_, _, m)| m.contents > 0);
    if reserve && (!only_if_empty || !clip) {
        reload(world, e, b);
    }
}

/// port: AutoTurret.PlayerStoppedLooting
#[crate::probe::hit]
pub fn player_stopped_looting(world: &mut World, e: Entity) {
    update_total_ammo(world, e);
    with_brain(world, e, |w, b| ensure_reloaded(w, e, b, false));
    update_total_ammo(world, e);
    let now = f64::from(time(world));
    with_brain(world, e, |_, b| b.next_shot = now);
}
