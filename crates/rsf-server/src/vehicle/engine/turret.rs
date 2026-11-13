//! `AttackHelicopterTurret`: the attack heli's gun turret (its `turretStoragePrefab` child). The
//! attached gun is slot 0's held entity, re-attached 0.5 s after an item with an entity comes or
//! goes (`OnItemAddedOrRemoved`: a per-frame poll of the inventory); `RefreshGunState` is an
//! `InvokeRandomized(0, 0.25, 0.05)` (lockstep: the shared list, its jitter a DoTick draw; else
//! every 0.25 s). The gunner's aim, fire and reload: `turret_aim`.

use bevy_ecs::prelude::*;

use crate::entity::invoke::{Invoke, schedule};
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized, is_invoking};
use crate::guns::magazine::{Magazine, ammo_def, weapon_fields};
use crate::loot::LootInventory;

pub const REFRESH: &str = "AttackHelicopterTurret.RefreshGunState";
pub const ATTACH: &str = "AttackHelicopterTurret.UpdateAttachedWeapon";
/// `GunStatus`
pub const NO_WEAPON: i32 = 0;
const READY: i32 = 1;
const RELOADING: i32 = 2;
const NO_AMMO: i32 = 3;

#[derive(Component, Debug, Clone, Default)]
pub struct Turret {
    pub gun_state: i32,
    /// `cachedClipAmmo` / `cachedInventoryAmmo`.
    pub clip: i32,
    pub inv: i32,
    /// `lastSentX` / `lastSentY`.
    pub last_sent: (f32, f32),
    /// `SetGunRotation`'s (xRot, yRot): the horizontal node at yaw `y`, the vertical at pitch `-x`.
    pub rot: (f32, f32),
    pub weapon: Option<Entity>,
    /// The aligned gun's muzzle in socket space; `.y` = `muzzleYOffset`.
    pub muzzle: rsf_physics::Vec3,
    /// The gun's `lastReloadTime` (only the turret reloads it here).
    pub reload_at: Option<f32>,
    /// The items as last polled (uid, has a held entity); `UpdateAttachedWeapon`'s pending due.
    seen: Vec<(u64, bool)>,
    attach_due: Option<f32>,
}

fn now(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

fn is_turret(world: &World, e: Entity) -> bool {
    crate::vehicle::prefab(world, e).is_some_and(|i| i.is("AttackHelicopterTurret"))
}

/// port: AttackHelicopterTurret.ServerInit — the gun-state invoke, `UpdateAmmoAmounts`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !is_turret(world, e) {
        return;
    }
    // a loaded turret's gun is its saved `heldEntityID`: slot 0's
    let seen = items(world, e);
    let weapon = slot0_weapon(world, e);
    world.entity_mut(e).insert(Turret { seen, weapon, ..Default::default() });
    if world.contains_resource::<InvokeHandler>() {
        invoke_randomized(world, e, REFRESH, 0.0, 0.25, 0.05);
    } else {
        schedule(world, e, Invoke::HeliTurretRefresh, 0.0);
    }
    update_ammo_amounts(world, e);
}

/// The attached gun, alive.
pub fn attached(world: &World, e: Entity) -> Option<Entity> {
    world.get::<Turret>(e)?.weapon.filter(|&w| world.get_entity(w).is_ok())
}

/// port: AttackHelicopterTurret.GetAmmoAmounts — the clip, and the inventory's ammo of the
/// magazine's types (ammo switching) or of its ammo type.
#[crate::probe::hit]
pub fn ammo_amounts(world: &World, e: Entity) -> (i32, i32) {
    let Some((w, m)) = attached(world, e).and_then(|w| Some((w, *world.get::<Magazine>(w)?))) else { return (0, 0) };
    let switching = weapon_fields(world, w).is_some_and(|f| f.magazine.allow_ammo_switching);
    let Some(c) = world.get::<LootInventory>(e) else { return (m.contents, 0) };
    let fits = |id: i32| if switching { ammo_def(world, id).is_some_and(|a| a.is_ammo(m.ammo_types)) } else { id == m.ammo_type };
    (m.contents, c.0.items.iter().filter(|i| fits(i.itemid)).map(|i| i.amount).sum())
}

/// port: AttackHelicopterTurret.UpdateAmmoAmounts
#[crate::probe::hit]
pub fn update_ammo_amounts(world: &mut World, e: Entity) {
    let (clip, inv) = ammo_amounts(world, e);
    if let Some(mut t) = world.get_mut::<Turret>(e) {
        (t.clip, t.inv) = (clip, inv);
    }
}

/// port: BaseProjectile.ServerIsReloading
#[crate::probe::hit]
pub fn is_reloading(world: &World, e: Entity, w: Entity) -> bool {
    let reload = weapon_fields(world, w).map_or(0.0, |f| f.reload_time);
    world.get::<Turret>(e).and_then(|t| t.reload_at).is_some_and(|at| now(world) < at + reload)
}

/// port: AttackHelicopterTurret.RefreshGunState — `SendNetworkUpdate` on a change.
#[crate::probe::hit]
pub fn refresh_gun_state(world: &mut World, e: Entity) {
    let state = match attached(world, e) {
        None => NO_WEAPON,
        Some(w) if world.get::<Magazine>(w).is_none() => READY,
        Some(w) if is_reloading(world, e, w) => RELOADING,
        Some(_) => {
            update_ammo_amounts(world, e);
            let t = world.get::<Turret>(e).cloned().unwrap_or_default();
            if t.clip == 0 && t.inv == 0 { NO_AMMO } else { READY }
        }
    };
    let Some(mut t) = world.get_mut::<Turret>(e) else { return };
    if t.gun_state != state {
        t.gun_state = state;
        world.entity_mut(e).insert(crate::entity::NetworkDirty);
    }
}

/// Ours' own repeat of [`refresh_gun_state`] outside lockstep.
pub fn refresh_invoke(world: &mut World, e: Entity) {
    refresh_gun_state(world, e);
    schedule(world, e, Invoke::HeliTurretRefresh, 0.25);
}

fn items(world: &World, e: Entity) -> Vec<(u64, bool)> {
    world.get::<LootInventory>(e).map(|c| c.0.items.iter().map(|i| (i.uid, i.held_entity != 0)).collect()).unwrap_or_default()
}

/// port: AttackHelicopterTurret.OnItemAddedOrRemoved — an item came or went (a stack merge is
/// neither); one with an entity: `UpdateAttachedWeapon` now if one is pending, again in 0.5 s
/// (lockstep: on the shared invoke list, which orders it against `RefreshGunState`); then
/// `UpdateAmmoAmounts`. A poll: every turret, each frame after the Update-phase moves.
#[crate::probe::hit]
pub fn poll(world: &mut World) {
    let turrets: Vec<Entity> = crate::entity::net_cached::with_query::<Entity, With<Turret>, _>(world, |q, w| q.iter(w).collect());
    let t = now(world);
    let lockstep = world.contains_resource::<InvokeHandler>();
    for e in turrets {
        if world.get::<Turret>(e).and_then(|x| x.attach_due).is_some_and(|d| d <= t) {
            update_attached_weapon(world, e);
        }
        let now_items = items(world, e);
        let Some(mut x) = world.get_mut::<Turret>(e) else { continue };
        let entity = |a: &[(u64, bool)], b: &[(u64, bool)]| a.iter().any(|i| i.1 && !b.contains(i));
        let (changed, held) = (x.seen != now_items, entity(&x.seen, &now_items) || entity(&now_items, &x.seen));
        x.seen = now_items;
        if !changed {
            continue;
        }
        if held {
            let pending = if lockstep { is_invoking(world, e, ATTACH) } else { x.attach_due.is_some() };
            if pending {
                update_attached_weapon(world, e);
            }
            if lockstep {
                invoke_randomized(world, e, ATTACH, 0.5, -1.0, 0.0);
            } else if let Some(mut x) = world.get_mut::<Turret>(e) {
                x.attach_due = Some(t + 0.5);
            }
        }
        update_ammo_amounts(world, e);
    }
}

/// Slot 0's held entity when it is a turret weapon (`TryAddWeaponToTurret`'s checks).
fn slot0_weapon(world: &World, e: Entity) -> Option<Entity> {
    let item = world.get::<LootInventory>(e)?.0.items.iter().find(|i| i.position == 0)?.clone();
    let def = world.resource::<crate::truth::ItemDefinitions>().get(item.itemid)?;
    if !matches!(def.category.as_str(), "Weapon" | "Fun") || item.held_entity == 0 {
        return None;
    }
    let w = *world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(item.held_entity))?;
    weapon_fields(world, w).filter(|f| f.usable_by_turret).map(|_| w)
}

/// port: AttackHelicopterTurret.UpdateAttachedWeapon — `TryAddWeaponToTurret` onto the socket
/// bone, `muzzleYOffset`, then `SendNetworkUpdate`. Not ported: the gun's local pose on the
/// wire (`attach_to_entity`'s), lights, generic visibility.
#[crate::probe::hit]
pub fn update_attached_weapon(world: &mut World, e: Entity) {
    let w = slot0_weapon(world, e);
    let old = world.get::<Turret>(e).and_then(|t| t.weapon);
    if let Some(w) = w {
        let bone = world.resource::<crate::truth::StringPool>().get("WeaponAttachPoint");
        crate::entity::held::attach_to_entity(world, w, e, bone);
        crate::autoturret::spin::on_added_removed_to_turret(world, w, true);
    } else if let Some(old) = old.filter(|&o| world.get_entity(o).is_ok()) {
        crate::autoturret::spin::warmup_tick(world, old, false);
    }
    let muzzle = w.map_or(rsf_physics::Vec3::ZERO, |w| aligned_muzzle(world, w));
    if let Some(mut t) = world.get_mut::<Turret>(e) {
        (t.weapon, t.muzzle) = (w, muzzle);
        t.attach_due = None;
    }
    world.entity_mut(e).insert(crate::entity::NetworkDirty);
}

/// `TryAddWeaponToTurret`'s pose (zOffsetScale −0.5) on the gun's truth `MuzzlePoint` (components.json
/// `TurretMuzzle`): rotated so the muzzle faces the socket's forward, shifted onto its x = 0 and
/// half the muzzle's distance back. The muzzle's socket-space point.
fn aligned_muzzle(world: &World, w: Entity) -> rsf_physics::Vec3 {
    use crate::math::unity as u;
    let Some((mp, mr)) = crate::vehicle::prefab(world, w).and_then(|i| {
        i.components.named_poses.iter().find(|(k, _)| k == "MuzzlePoint").and_then(|(_, v)| v.first().copied())
    }) else {
        return rsf_physics::Vec3::ZERO;
    };
    let p = u::rotate(u::inverse(mr), mp);
    let local = rsf_physics::v3(-p.x, 0.0, 0.0);
    let num = u::magnitude(p);
    let local = rsf_physics::v3(local.x, local.y, local.z + num * -0.5);
    local + p
}

/// The heli's turret child.
pub fn turret_of(world: &mut World, heli: Entity) -> Option<Entity> {
    super::car::children(world, heli, "AttackHelicopterTurret").into_iter().next()
}

/// `GetTurret().InputTick(gunnerInputState)` for the heli's gunner (`Env::turret_input_tick`).
pub fn input_tick(world: &mut World, heli: Entity, player: Option<Entity>, fire1: bool, reload: bool) -> bool {
    let (Some(t), Some(p)) = (turret_of(world, heli), player) else { return false };
    super::turret_aim::input_tick(world, heli, t, p, &super::turret_aim::Gunner { fire1, reload })
}

/// `turret.UpdateAmmoAmounts(); turret.InventoryAmmo`
pub fn inventory_ammo(world: &mut World, heli: Entity) -> i32 {
    let Some(t) = turret_of(world, heli) else { return 0 };
    update_ammo_amounts(world, t);
    world.get::<Turret>(t).map_or(0, |x| x.inv)
}

/// The dump's ` g=GunState:ClipAmmo:InventoryAmmo:lastSentX:lastSentY:GunXAngle:GunYAngle` (an
/// armed turret only; floats as bits).
pub fn dump(world: &mut World, heli: Entity) -> String {
    let Some(t) = turret_of(world, heli).filter(|&t| attached(world, t).is_some()) else { return String::new() };
    let x = world.get::<Turret>(t).cloned().unwrap_or_default();
    let (gx, gy) = super::turret_aim::gun_angles(world, t);
    let b = |f: f32| format!("0x{:08x}", f.to_bits());
    format!(" g={}:{}:{}:{}:{}:{}:{}", x.gun_state, x.clip, x.inv, b(x.last_sent.0), b(x.last_sent.1), b(gx), b(gy))
}
