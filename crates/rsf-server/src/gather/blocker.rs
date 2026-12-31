//! A hit on a monument blocker: a tool does its own damage, and is paid for it.

use bevy_ecs::prelude::*;

use super::dispense::{assign_finish_bonus, give_resources_for_damage};
use super::dispenser::Dispenser;
use super::resource::{self, Resource};
use crate::combat::hit::HitInfo;
use crate::monument_blocker as blocker;

/// port: MonumentBlocker.OnAttacked
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    if world.get::<Resource>(e).is_none_or(|r| r.killed) {
        return;
    }
    let damage = resource::protected_total(world, e, info);
    let gathers = info.can_gather && world.get::<Dispenser>(e).is_some() && info.damage_types.is_melee_type();
    if gathers {
        give_gather_resources(world, e, info, damage);
    }
    let Some(mut r) = world.get_mut::<Resource>(e) else { return };
    r.health -= damage;
    if r.health <= 0.0 {
        if gathers {
            give_finish_bonus(world, e, info);
        }
        resource::on_died(world, e, info);
    } else {
        super::stage::on_health_changed(world, e);
        blocker::sync_health(world, e);
    }
}

/// port: MonumentBlocker.GiveGatherResources
#[crate::probe::hit]
fn give_gather_resources(world: &mut World, e: Entity, info: &HitInfo, damage: f32) {
    let pending = blocker::pending_gather(world, e, damage);
    let at = [world.get::<Resource>(e).map_or(0.0, |r| r.health), resource::max_health(world, e)];
    let destroy = destroy_fraction(world, e, info);
    let paid = give_resources_for_damage(world, e, info.initiator, pending, destroy, at);
    blocker::pending_gather(world, e, -paid);
}

/// port: MonumentBlocker.GiveFinishBonus
#[crate::probe::hit]
fn give_finish_bonus(world: &mut World, e: Entity, info: &HitInfo) {
    let Some(d) = world.get::<Dispenser>(e).cloned() else { return };
    let destroy = destroy_fraction(world, e, info);
    if info.initiator.is_none() || destroy >= d.max_destroy_fraction_for_finish_bonus {
        return;
    }
    assign_finish_bonus(world, e, &d, info.initiator, 1.0 - destroy);
}

/// port: MonumentBlocker.GetDestroyFraction — 0 without a melee weapon.
#[crate::probe::hit]
fn destroy_fraction(world: &World, e: Entity, info: &HitInfo) -> f32 {
    world.get::<Dispenser>(e).and_then(|d| resource::gather_entry(world, info, d)).map_or(0.0, |g| g.destroy_fraction)
}
