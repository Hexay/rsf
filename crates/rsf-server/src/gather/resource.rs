//! `ResourceEntity` (trees, ore nodes): health tracking the dispenser, `DoGather`, death.

use bevy_ecs::prelude::*;

use super::dispenser::Dispenser;
use super::{ore, tree};
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::position;
use crate::entity::held::{owner_item_lose_condition, send_punch};
use crate::entity::{Networkable, kill};
use crate::rand;
use crate::truth::fields::GatherEntry;
use crate::truth::{ItemDefinitions, PrefabInfo, Prefabs, Protections};

/// `ResourceEntity.health` / `isKilled`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Resource {
    pub health: f32,
    pub killed: bool,
}

fn info(world: &World, e: Entity) -> Option<&PrefabInfo> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)
}

/// `ResourceEntity.MaxHealth` (`startHealth`).
pub fn max_health(world: &World, e: Entity) -> f32 {
    info(world, e).and_then(|p| p.start_health).unwrap_or(0.0)
}

/// port: ResourceEntity.ServerInit — full health (a staged resource from disk restarts there,
/// StagedResourceEntity.Load), the dispenser initialised; trees and ores get their minigame state.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(p) = info(world, e).filter(|p| p.is("ResourceEntity")) else {
        return;
    };
    let health = p.start_health.unwrap_or(0.0);
    let dispenser = p
        .components
        .dispenser
        .as_ref()
        .and_then(|d| Dispenser::new(d, world.resource::<ItemDefinitions>()));
    let (is_tree, is_ore) = (p.is("TreeEntity"), p.is("OreResourceEntity"));
    world.entity_mut(e).insert(Resource {
        health,
        killed: false,
    });
    if let Some(d) = dispenser {
        world.entity_mut(e).insert(d);
    }
    if is_tree {
        tree::server_init(world, e);
    } else if is_ore {
        world.entity_mut(e).insert(ore::OreState::default());
    }
}

/// `BaseEntity.OnAttacked` for a resource: the tree and ore overrides, else ResourceEntity's.
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    let Some(is) = self::info(world, e).map(|p| ["TreeEntity", "OreResourceEntity", "MonumentBlocker"].map(|t| p.is(t))) else {
        return;
    };
    if is[0] {
        tree::on_attacked(world, e, info);
        crate::vehicle::vine::trees::on_attacked(world, e, info.initiator);
    } else if is[1] {
        ore::on_attacked(world, e, info);
    } else if is[2] {
        super::blocker::on_attacked(world, e, info);
    } else {
        base_on_attacked(world, e, info);
    }
}

/// port: ResourceEntity.OnAttacked — the dispenser gathers (a gathering tool's hit then does no
/// damage of its own); otherwise protection-scaled damage. No `server.meleedamage`, no network
/// update: a tree's health is disk-only, an ore networks its stage (`ore`).
#[crate::probe::hit]
pub fn base_on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    if world.get::<Resource>(e).is_none_or(|r| r.killed) {
        return;
    }
    if world.get::<Dispenser>(e).is_some() {
        do_gather(world, e, info);
    }
    if info.did_gather {
        return;
    }
    let total = protected_total(world, e, info);
    let Some(mut r) = world.get_mut::<Resource>(e) else {
        return;
    };
    r.health -= total;
    if r.health <= 0.0 {
        on_died(world, e, info);
    } else {
        super::stage::on_health_changed(world, e);
    }
}

/// `baseProtection.Scale(info.damageTypes)`, then their `Total()`.
pub(super) fn protected_total(world: &World, e: Entity, info: &mut HitInfo) -> f32 {
    let protection = self::info(world, e)
        .and_then(|p| p.fields.resource.as_ref().and_then(|r| r.base_protection.clone()))
        .and_then(|n| world.resource::<Protections>().get(&n).copied());
    if let Some(p) = protection {
        p.scale(&mut info.damage_types.0);
    }
    info.damage_types.total()
}

/// port: ResourceEntity.OnDied — trees fall first (`tree::on_died`); the rest is `Kill()`, a monument blocker's with gibs.
#[crate::probe::hit]
pub(super) fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    if self::info(world, e).is_some_and(|p| p.is("TreeEntity")) {
        return tree::on_died(world, e, info);
    }
    if self::info(world, e).is_some_and(|p| p.is("OreResourceEntity")) {
        ore::cleanup_bonus(world, e);
    }
    if let Some(mut r) = world.get_mut::<Resource>(e) {
        r.killed = true;
    }
    let mode = crate::monument_blocker::kill_mode(world, e);
    kill::kill_mode(world, e, mode);
}

/// What the hit's melee weapon does to `d`'s resource type (`GetGatherInfoFromIndex`).
pub(super) fn gather_entry(world: &World, info: &HitInfo, d: &Dispenser) -> Option<GatherEntry> {
    let melee = self::info(world, info.weapon?)?.fields.melee.as_ref()?;
    Some(melee.gathering[d.gather_type as usize])
}

/// port: ResourceDispenser.DoGather —the tool's `GatherPropertyEntry` for this resource type
/// (gather damage × `gatherScale`), its punch and condition loss, the resources given, then
/// the fraction taken applied back as one Generic hit (the finish bonus when emptied). The
/// dispenser's entity is a `ResourceEntity` or a combat entity (an animal corpse).
#[crate::probe::hit]
pub(crate) fn do_gather(world: &mut World, e: Entity, info: &mut HitInfo) {
    if !info.can_gather || info.did_gather {
        return;
    }
    let Some(d) = world.get::<Dispenser>(e).cloned() else {
        return;
    };
    let (gather_damage, destroy_fraction) = match (gather_entry(world, info, &d), info.weapon) {
        (Some(entry), Some(weapon)) => {
            let dmg = entry.gather_damage * info.gather_scale;
            if dmg == 0.0 {
                return;
            }
            let x = rand::range(world, "ResourceDispenser.DoGather", 0.5, 1.0);
            let y = rand::range(world, "ResourceDispenser.DoGather", -0.25, -0.5);
            let punch = rsf_physics::v3(x, y, 0.0) * -30.0 * (entry.condition_lost / 6.0);
            send_punch(world, weapon, punch, 0.05);
            if owner_item_lose_condition(world, weapon, entry.condition_lost) {
                return;
            }
            info.did_gather = true;
            (dmg, entry.destroy_fraction)
        }
        _ => (info.damage_types.total(), 0.5),
    };
    let resource = world.get::<Resource>(e).map(|r| r.health);
    let health = resource.unwrap_or_else(|| crate::combat::state::health(world, e));
    let max = max_health(world, e);
    let before = d.fraction_remaining;
    let mut d = d;
    super::dispense::give_resources(world, e, &mut d, info.initiator, [gather_damage, destroy_fraction], [health, max]);
    let damage = if d.fraction_remaining <= 0.0 {
        if info.did_gather && destroy_fraction < d.max_destroy_fraction_for_finish_bonus {
            super::dispense::assign_finish_bonus(world, e, &d, info.initiator, 1.0 - destroy_fraction);
        }
        max
    } else {
        ((f64::from(before) - f64::from(d.fraction_remaining)) * f64::from(max)) as f32
    };
    world.entity_mut(e).insert(d);
    let at = position(world, e).unwrap_or_default();
    let mut hit = HitInfo::new_damage(
        info.initiator,
        e,
        damage::GENERIC,
        damage,
        at,
        info.point_start,
    );
    hit.gather_scale = 0.0;
    hit.point_end = info.point_end;
    hit.weapon = info.weapon;
    if resource.is_some() {
        on_attacked(world, e, &mut hit);
    } else {
        crate::melee::on_attacked(world, e, &mut hit);
    }
}
