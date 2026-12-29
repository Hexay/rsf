//! The MLRS's storages and firing: `UpdateStorageState`, `Fire`, `FireNextRocket` (a 0.5 s
//! `InvokeRepeating` per tube, each rocket aimed at a random point of the target area),
//! `EndFiring` (the aiming module loses condition; `Broken` for `brokenDownMinutes`).

use bevy_ecs::prelude::*;
use rsf_physics::v3;

use super::{FIRING, HAS_MODULE, Mlrs, aim};
use crate::base::flags;
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized};
use crate::loot::LootInventory;
use crate::math::unity as u;

pub const FIRE_NEXT: &str = "MLRS.FireNextRocket";
const AMMO: &str = "ammo.rocket.mlrs";
const RADIUS_MODS: [f32; 4] = [0.1, 0.2, 1.0 / 3.0, 2.0 / 3.0];

fn storage(world: &mut World, e: Entity, field: &str) -> Option<Entity> {
    let info = crate::vehicle::prefab(world, e)?.clone();
    crate::vehicle::loot::child_storage(world, &info, e, field)
}

fn rocket_item(world: &World) -> i32 {
    world.resource::<crate::truth::ItemDefinitions>().by_name(AMMO).map_or(0, |d| d.itemid)
}

/// port: MLRS.TryGetAimingModule — the dashboard storage's first item (uid).
#[crate::probe::hit]
pub fn aiming_module(world: &mut World, e: Entity) -> Option<u64> {
    let dash = storage(world, e, "dashboardStoragePrefab")?;
    world.get::<LootInventory>(dash)?.0.items.first().map(|i| i.uid)
}

/// `GetRocketContainer().inventory.GetAmmoAmount(AmmoTypes.MLRS_ROCKET)`.
fn rocket_count(world: &mut World, e: Entity) -> Option<i32> {
    let id = rocket_item(world);
    let s = storage(world, e, "rocketStoragePrefab")?;
    Some(world.get::<LootInventory>(s).map_or(0, |c| c.0.items.iter().filter(|i| i.itemid == id).map(|i| i.amount).sum()))
}

/// port: MLRS.UpdateStorageState — `Reserved8` = an aiming module; the rocket count. `false` where
/// vanilla throws: no rocket container (a save's stale `rocketStorageID`); the caller aborts.
#[crate::probe::hit]
pub fn update_storage_state(world: &mut World, e: Entity, m: &mut Mlrs) -> bool {
    let module = aiming_module(world, e).is_some();
    flags::set(world, e, HAS_MODULE, module);
    let Some(n) = rocket_count(world, e) else { return false };
    m.ammo = n;
    true
}

/// The rocket and dashboard storages' net ids (0 until spawned).
pub fn storage_ids(world: &mut World, e: Entity) -> (u64, u64) {
    let id = |world: &mut World, field: &str| storage(world, e, field).and_then(|s| world.get::<crate::entity::Networkable>(s)).map_or(0, |n| n.id.0);
    (id(world, "rocketStoragePrefab"), id(world, "dashboardStoragePrefab"))
}

/// port: MLRS.Fire — usable, rockets, not firing nor realigning and mounted: `Reserved6`, the
/// owner, `InvokeRepeating(FireNextRocket, 0, 0.5)` from the last loaded tube (raid windows: no
/// softcore mode here). `false` where `UpdateStorageState` throws.
#[crate::probe::hit]
pub fn fire(world: &mut World, e: Entity, owner: Entity) -> bool {
    let Some(mut m) = world.get::<Mlrs>(e).cloned() else { return true };
    if !update_storage_state(world, e, &mut m) {
        return false;
    }
    let can_fire = super::can_be_used(world, e) && m.ammo > 0 && !super::is_firing_rockets(world, e) && !m.realigning;
    if can_fire
        && crate::vehicle::mount::mounted_on(world, e).is_some()
        && !crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnMlrsFire, e, owner)
    {
        flags::set(world, e, FIRING, true);
        m.radius_mod = 0;
        m.next_rocket = (m.ammo - 1).min(m.def.tubes.len() as i32 - 1);
        m.owner = Some(owner);
        invoke_randomized(world, e, FIRE_NEXT, 0.0, 0.5, 0.0);
        crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnMlrsFired, e, owner);
    }
    world.entity_mut(e).insert(m);
    true
}

fn add_item(world: &mut World, storage: Entity, shortname: &str, amount: i32) {
    let Some(id) = world.resource::<crate::truth::ItemDefinitions>().by_name(shortname).map(|d| d.itemid) else { return };
    let Some(item) = crate::item_create::create(world, id, amount) else { return };
    if let Some(mut c) = world.get_mut::<LootInventory>(storage) {
        let _ = c.0.insert(item);
        c.0.dirty = true;
    }
}

/// port: MLRS.AdminFixUp — an aiming module when the flag lacks one, rocket stacks until the
/// count reaches capacity × stack size (each a full stack), repaired.
#[crate::probe::hit]
pub fn admin_fix_up(world: &mut World, e: Entity) -> bool {
    if crate::combat::state::is_dead(world, e) || super::is_firing_rockets(world, e) {
        return false;
    }
    if !super::has_aiming_module(world, e)
        && let Some(dash) = storage(world, e, "dashboardStoragePrefab")
    {
        add_item(world, dash, "aiming.module.mlrs", 1);
    }
    let Some(rockets) = storage(world, e, "rocketStoragePrefab") else { return false };
    let stack = world.resource::<crate::truth::ItemDefinitions>().by_name(AMMO).map_or(1, |d| d.stackable);
    let cap = world.get::<LootInventory>(rockets).map_or(0, |c| c.0.capacity);
    let ammo = world.get::<Mlrs>(e).map_or(0, |m| m.ammo);
    let mut left = cap * stack - ammo;
    while left > 0 && ammo < cap * stack {
        add_item(world, rockets, AMMO, stack);
        left -= left.min(stack);
    }
    flags::set(world, e, flags::BROKEN, false);
    world.entity_mut(e).insert(crate::entity::NetworkDirty);
    true
}

/// port: MLRS.EndFiring
#[crate::probe::hit]
fn end_firing(world: &mut World, e: Entity, m: &mut Mlrs) {
    cancel_invoke(world, e, FIRE_NEXT);
    m.owner = None;
    let dash = storage(world, e, "dashboardStoragePrefab");
    let first = dash.and_then(|d| world.get::<LootInventory>(d)?.0.items.first().map(|i| i.uid));
    let loss = match (dash, first) {
        (Some(d), Some(uid)) => crate::plugins::item_hooks::lose_condition(world, d, uid, 1.0),
        _ => 1.0,
    };
    if let Some(dash) = dash
        && let Some(mut c) = world.get_mut::<LootInventory>(dash)
        && let Some(item) = c.0.items.first_mut()
    {
        let (dirty, broke) = item.lose_condition(loss);
        // Item.OnBroken: `maxCondition <= 5` → Remove (the repairable test is not ported)
        let removed = broke && item.condition.is_some_and(|(_, max)| max <= 5.0);
        let uid = item.uid;
        c.0.dirty |= dirty;
        if removed {
            crate::item::removes::queue_loot(world, dash, uid);
        }
    }
    flags::set_local(world, e, FIRING, false);
    flags::set_local(world, e, flags::BROKEN, true);
    let f = flags::get(world, e);
    crate::guns::broadcast::send_flags(world, e, f);
    m.broken_at = crate::determinism::start::time(world);
    crate::plugins::event_hooks::one(world, rsf_plugins::Hook::OnMlrsFiringEnded, e);
}

/// port: MLRS.FireNextRocket — the next tube's rocket at `TrueHitPos` plus a point of the target
/// area (`insideUnitCircle × (targetAreaRadius − RocketDamageRadius) × radiusMods[i]`), its
/// gravity set to the aim's `requiredGravity`; out of rockets or tubes → `EndFiring`.
#[crate::probe::hit]
pub fn fire_next_rocket(world: &mut World, e: Entity) {
    let Some(mut m) = world.get::<Mlrs>(e).cloned() else { return };
    let Some(n) = rocket_count(world, e) else { return };
    m.ammo = n;
    if m.next_rocket < 0 || m.next_rocket >= m.ammo || flags::has(world, e, flags::BROKEN) {
        end_firing(world, e, &mut m);
        world.entity_mut(e).insert(m);
        return;
    }
    let (fp, _, rot) = aim::firing_point(world, e, &m);
    let tube = m.def.tubes[m.next_rocket as usize];
    let off = u::rotate(rot, tube);
    let pos = v3((f64::from(fp.x) + f64::from(off.x)) as f32, (f64::from(fp.y) + f64::from(off.y)) as f32, (f64::from(fp.z) + f64::from(off.z)) as f32);
    let mult = RADIUS_MODS.get(m.radius_mod as usize).copied().unwrap_or(1.0);
    m.radius_mod += 1;
    let (cx, cy) = crate::rand::inside_unit_circle(world, "MLRS.FireNextRocket");
    let span = (f64::from(m.def.target_area_radius) - f64::from(m.def.damage_radius)) as f32;
    let (px, py) = ((f64::from(cx) * f64::from(span)) as f32, (f64::from(cy) * f64::from(span)) as f32);
    let (px, py) = ((f64::from(px) * f64::from(mult)) as f32, (f64::from(py) * f64::from(mult)) as f32);
    let target = v3((f64::from(m.true_hit.x) + f64::from(px)) as f32, m.true_hit.y, (f64::from(m.true_hit.z) + f64::from(py)) as f32);
    let d = &m.def;
    let (dir, gravity) = aim::aim_to_target(fp, target, d.rocket_speed, d.v_rot_max, d.rocket_base_gravity, d.min_range);
    let id = rocket_item(world);
    let fired = storage(world, e, "rocketStoragePrefab")
        .and_then(|s| crate::vehicle::engine::torpedo::try_fire_projectile_ent(world, e, s, |i| i == id, pos, dir, m.owner, 0.0, 0.0));
    match fired {
        Some(proj) => {
            if let Some(mut b) = proj.and_then(|p| world.get_mut::<crate::weapons::flight::Body>(p))
                && let Some(sp) = b.def.server_projectile.as_mut()
            {
                sp.gravity_modifier = (f64::from(gravity) / -f64::from(aim::GRAVITY_Y)) as f32;
            }
            m.next_rocket -= 1;
        }
        None => end_firing(world, e, &mut m),
    }
    world.entity_mut(e).insert(m);
}
