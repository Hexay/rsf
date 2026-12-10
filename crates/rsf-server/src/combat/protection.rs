//! A player's protection from what it wears (`ItemModWearable`): `ProtectionProperties.Add(items,
//! area)` per hit area, `UpdateProtectionFromClothing`'s whole-body base protection, and the
//! condition each protecting item loses to a hit (`ItemModWearable.OnAttacked`).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::convars;
use super::damage;
use super::data::CombatData;
use super::hit::HitInfo;
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::item::moves::WEAR;
use crate::truth::fields::DAMAGE_TYPES;
use crate::truth::protection::Protection;
use crate::truth::{ItemDefinitions, Protections};

/// `ProtectionProperties.amounts`.
pub type Amounts = [f32; DAMAGE_TYPES];

/// port: ItemModWearable.ProtectsArea — `armorProperties.Contains(area)`; `area` −1 is every bit.
#[crate::probe::hit]
fn protects_area(world: &World, item: &Item, area: i32) -> bool {
    let defs = world.resource::<ItemDefinitions>();
    let Some(armor) = defs.get(item.itemid).and_then(|d| d.wear_armor.as_deref()) else {
        return false;
    };
    world
        .get_resource::<CombatData>()
        .and_then(|c| c.armor.get(armor))
        .is_some_and(|a| a & area != 0)
}

fn item_protection(world: &World, item: &Item) -> Option<Protection> {
    let defs = world.resource::<ItemDefinitions>();
    let name = defs.get(item.itemid)?.wear_protection.as_deref()?;
    world.resource::<Protections>().get(name).copied()
}

/// port: ItemModWearable.ConditionProtectionScale — a broken item protects a quarter.
#[crate::probe::hit]
fn condition_scale(item: &Item) -> f32 {
    if item.is_broken() { 0.25 } else { 1.0 }
}

fn wear_items(world: &World, player: Entity) -> Vec<Item> {
    world
        .get::<PlayerInventory>(player)
        .map(|i| i.containers.0[WEAR].items.clone())
        .unwrap_or_else(|| crate::npc::wear(world, player))
}

/// port: ProtectionProperties.Add(List<Item>,HitArea,float) — each protecting item's
/// `CollectProtection` (`Add(protectionProperties, ConditionProtectionScale × multiplier)`; no
/// armor slots yet).
#[crate::probe::hit]
pub fn add_items(world: &World, player: Entity, area: i32, multiplier: f32, out: &mut Amounts) {
    for item in wear_items(world, player) {
        if !protects_area(world, &item, area) {
            continue;
        }
        if let Some(p) = item_protection(world, &item) {
            let scale = condition_scale(&item) * multiplier;
            for (o, a) in out.iter_mut().zip(p.0) {
                *o += a * scale;
            }
        }
    }
}

/// port: BasePlayer.ScaleDamage's `cachedProtection` — the area's protection with the
/// `server.*armor` multipliers.
#[crate::probe::hit]
pub fn area_protection(world: &World, player: Entity, area: i32) -> Amounts {
    let mut p = [0.0; DAMAGE_TYPES];
    add_items(world, player, area, 1.0, &mut p);
    p[damage::ARROW] *= convars::ARROW_ARMOR;
    p[damage::BULLET] *= convars::BULLET_ARMOR;
    for t in [damage::SLASH, damage::BLUNT, damage::STAB] {
        p[t] *= convars::MELEE_ARMOR;
    }
    p[damage::BLEEDING] *= convars::BLEEDING_ARMOR;
    p
}

/// port: BasePlayer.UpdateProtectionFromClothing (`baseProtection`) — every wearable's
/// protection, a sixth of it but AntiVehicle 1, RadiationExposure and BeeSting whole; radiation
/// clamped to [-1, MaxExposureProtection], explosion to [0, max_explosive_protection]. Vanilla
/// caches it per clothing change, so a wearable that breaks in place keeps its unbroken share
/// until the next one; this computes it per hit.
#[crate::probe::hit]
pub fn base_protection(world: &World, player: Entity) -> Amounts {
    let mut p = [0.0; DAMAGE_TYPES];
    add_items(world, player, -1, 1.0, &mut p);
    let sixth = 1.0 / 6.0;
    for (i, a) in p.iter_mut().enumerate() {
        match i {
            damage::ANTI_VEHICLE => *a = 1.0,
            damage::RADIATION_EXPOSURE | damage::BEE_STING => {}
            _ => *a *= sixth,
        }
    }
    let r = &mut p[damage::RADIATION_EXPOSURE];
    *r = r.mono_clamp(-1.0, convars::MAX_EXPOSURE_PROTECTION);
    let x = &mut p[damage::EXPLOSION];
    *x = x.mono_clamp(0.0, convars::MAX_EXPLOSIVE_PROTECTION);
    p
}

/// port: ProtectionProperties.Scale(DamageTypeList,float) — non-zero amounts only.
#[crate::probe::hit]
pub fn scale(p: &Amounts, info: &mut HitInfo) {
    for (t, &a) in p.iter().enumerate() {
        if a != 0.0 {
            info.damage_types.scale(t, 1.0 - a.mono_clamp(-1.0, 1.0));
        }
    }
}

/// port: BasePlayer.OnAttacked's wear loop → ItemModWearable.OnAttacked — each item protecting
/// the hit's area loses `Σ clamp(damage × GetProtection, 0, condition)`, stopping once that
/// reaches its condition. TODO the broken-headgear drop (`IsHeadgear` needs `Wearable` data).
#[crate::probe::hit]
pub fn wear_on_attacked(world: &mut World, player: Entity, area: i32, info: &HitInfo) {
    let items: Vec<Item> = wear_items(world, player)
        .into_iter()
        .filter(|i| protects_area(world, i, area))
        .collect();
    for item in &items {
        let Some((cond, _)) = item.condition else {
            continue;
        };
        let prot = item_protection(world, item).map_or([0.0; DAMAGE_TYPES], |p| p.0);
        let scale = condition_scale(item);
        let mut loss = 0.0f32;
        for (t, &p) in prot.iter().enumerate() {
            if !info.damage_types.has(t) {
                continue;
            }
            loss += (info.damage_types.get(t) * (p * scale)).mono_clamp(0.0, cond);
            if loss >= cond {
                break;
            }
        }
        let loss = crate::plugins::item_hooks::lose_condition(world, player, item.uid, loss);
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(player)
            && let Some(i) = inv.containers.0[WEAR].find(item.uid)
        {
            let (dirty, _) = inv.containers.0[WEAR].items[i].lose_condition(loss);
            if dirty {
                inv.containers.0[WEAR].dirty = true;
            }
        }
    }
}
