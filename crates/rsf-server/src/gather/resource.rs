//! `ResourceEntity` (trees, ore nodes): health tracking the dispenser, `DoGather`, death.

use bevy_ecs::prelude::*;

use super::dispenser::Dispenser;
use super::give::{GiveOptions, GiveReason, create, give_split, through_hook};
use super::pins::ActionGives;
use super::yield_bonus::gather_bonus;
use super::{ore, tree};
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::position;
use crate::entity::held::{owner_item_lose_condition, send_punch};
use crate::entity::{Networkable, kill};
use crate::plugins::hooks;
use rsf_plugins::{Hook, Site};
use crate::rand;

const GIVE_RESOURCES: &str = "ResourceDispenser.GiveResources";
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
    let Some((is_tree, is_ore)) = self::info(world, e).map(|p| (p.is("TreeEntity"), p.is("OreResourceEntity"))) else {
        return;
    };
    if is_tree {
        tree::on_attacked(world, e, info);
    } else if is_ore {
        ore::on_attacked(world, e, info);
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
    let protection = self::info(world, e)
        .and_then(|p| p.fields.resource.as_ref().and_then(|r| r.base_protection.clone()))
        .and_then(|n| world.resource::<Protections>().get(&n).copied());
    if let Some(p) = protection {
        p.scale(&mut info.damage_types.0);
    }
    let total = info.damage_types.total();
    let Some(mut r) = world.get_mut::<Resource>(e) else {
        return;
    };
    r.health -= total;
    if r.health <= 0.0 {
        on_died(world, e, info);
    } else {
        super::stage::on_health_changed(world, e);
        crate::monument_blocker::sync_health(world, e);
    }
}

/// port: ResourceEntity.OnDied — trees fall first (`tree::on_died`); the rest is `Kill()`, a monument blocker's with gibs.
#[crate::probe::hit]
fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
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

/// port: ResourceDispenser.DoGather — the tool's `GatherPropertyEntry` for this resource type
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
    let melee = info
        .weapon
        .and_then(|w| world.get::<Networkable>(w))
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.melee.clone());
    let (gather_damage, destroy_fraction) = match (&melee, info.weapon) {
        (Some(m), Some(weapon)) => {
            let entry = m.gathering[d.gather_type as usize];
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
    let pinned = world
        .get_resource::<ActionGives>()
        .and_then(|g| g.pinned().map(<[_]>::to_vec));
    let player = info.initiator;
    let kind = d.gather_type as i32;
    let start_of = |list: &[super::dispenser::ItemAmount], id: i32| list.iter().find(|i| i.itemid == id).map_or(0.0, |i| i.start);
    // port: ResourceDispenser.GiveResources, split around the GiveResourceFromItem route (its body).
    let mut r = rand::take(world, GIVE_RESOURCES);
    let pick = (gather_damage > 0.0).then(|| d.pick(&mut r, pinned.as_deref())).flatten();
    let mut rng = Some(r);
    if let Some(i) = pick {
        let itemid = d.contained[i].itemid;
        let give = |world: &mut World, [g, f]: [f32; 2]| {
            let Some(mut r) = rng.take() else { return };
            let given = d.give_picked(i, &mut r, pinned.as_deref(), Some((g, f)), health, max);
            rand::put(world, GIVE_RESOURCES, r);
            let (Some(player), Some((itemid, n))) = (player, given) else { return };
            let bonus = gather_bonus(world, e, Some(player), d.gather_type, itemid, start_of(&d.contained, itemid), n);
            if let Some(item) = create(world, itemid, n + bonus)
                && let Some(item) = through_hook(world, item, |w, i| {
                    hooks::dispenser_gather(w, e, player, kind, i) || {
                        hooks::dispenser_gathered(w, Hook::OnDispenserGathered, e, player, kind, i);
                        false
                    }
                })
            {
                give_split(world, player, item, GiveReason::ResourceHarvested, GiveOptions::BackpackOverflow);
            }
        };
        dispense(world, Site::ResourceDispenserGiveResourceFromItem, e, player, itemid, [gather_damage, destroy_fraction], give);
        if let Some(r) = rng.take() {
            d.update_vars();
            rand::put(world, GIVE_RESOURCES, r);
        }
    }
    let damage = if d.fraction_remaining <= 0.0 {
        if info.did_gather && destroy_fraction < d.max_destroy_fraction_for_finish_bonus {
            let assign = |world: &mut World, [fraction, _]: [f32; 2]| {
                ore::finish_bonus_assigned(world, e);
                for (itemid, n) in d.finish_bonus(fraction) {
                    let n = n + gather_bonus(world, e, player, d.gather_type, itemid, start_of(&d.finish_bonus, itemid), n);
                    if let (Some(p), Some(item)) = (player, create(world, itemid, n))
                        && let Some(item) = through_hook(world, item, |w, i| {
                            hooks::dispenser_bonus(w, e, p, kind, i);
                            hooks::dispenser_gathered(w, Hook::OnDispenserBonusReceived, e, p, kind, i);
                            false
                        })
                    {
                        give_split(world, p, item, GiveReason::ResourceHarvested, GiveOptions::BackpackOverflow);
                    }
                }
            };
            dispense(world, Site::ResourceDispenserAssignFinishBonus, e, player, 0, [1.0 - destroy_fraction, 0.0], assign);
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

/// A dispenser method's body (`f` = its float arguments), inside its Harmony patches when a
/// player gathers.
fn dispense(world: &mut World, site: Site, e: Entity, player: Option<Entity>, itemid: i32, f: [f32; 2], body: impl FnOnce(&mut World, [f32; 2])) {
    match player {
        Some(p) => crate::plugins::route::dispenser_gate(world, site, e, p, itemid, f, body),
        None => body(world, f),
    }
}
