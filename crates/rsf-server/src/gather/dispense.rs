//! What a hit takes out of a `ResourceDispenser` into the player's inventory: `GiveResources`, `AssignFinishBonus`
//! (their amounts are `dispenser`'s), and a monument blocker's `GiveResourcesForDamage`.

use bevy_ecs::prelude::*;

use super::dispenser::{Dispenser, ItemAmount};
use super::give::{GiveOptions, GiveReason, create, give_split, through_hook};
use super::ore;
use super::pins::ActionGives;
use super::yield_bonus::gather_bonus;
use crate::plugins::hooks;
use crate::rand;
use rsf_plugins::{Hook, Site};

const GIVE_RESOURCES: &str = "ResourceDispenser.GiveResources";

fn start_of(list: &[ItemAmount], id: i32) -> f32 {
    list.iter().find(|i| i.itemid == id).map_or(0.0, |i| i.start)
}

/// `ResourceDispenser.GiveResources` of `damage` and `destroy` on `e` at `[health, max health]`, split around the
/// GiveResourceFromItem route (its body).
pub(super) fn give_resources(world: &mut World, e: Entity, d: &mut Dispenser, player: Option<Entity>, [damage, destroy]: [f32; 2], [health, max]: [f32; 2]) {
    let pinned = world
        .get_resource::<ActionGives>()
        .and_then(|g| g.pinned().map(<[_]>::to_vec));
    let kind = d.gather_type as i32;
    let mut r = rand::take(world, GIVE_RESOURCES);
    let pick = (damage > 0.0).then(|| d.pick(&mut r, pinned.as_deref())).flatten();
    let mut rng = Some(r);
    let Some(i) = pick else { return };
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
    gated(world, Site::ResourceDispenserGiveResourceFromItem, e, player, itemid, [damage, destroy], give);
    if let Some(r) = rng.take() {
        d.update_vars();
        rand::put(world, GIVE_RESOURCES, r);
    }
}

/// `ResourceDispenser.AssignFinishBonus`.
pub(super) fn assign_finish_bonus(world: &mut World, e: Entity, d: &Dispenser, player: Option<Entity>, fraction: f32) {
    let kind = d.gather_type as i32;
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
    gated(world, Site::ResourceDispenserAssignFinishBonus, e, player, 0, [fraction, 0.0], assign);
}

/// port: ResourceDispenser.GiveResourcesForDamage — only whole items' worth of `damage` is paid; the damage paid for.
#[crate::probe::hit]
pub(super) fn give_resources_for_damage(world: &mut World, e: Entity, player: Option<Entity>, damage: f32, destroy: f32, [health, max]: [f32; 2]) -> f32 {
    let Some(mut d) = world.get::<Dispenser>(e).cloned() else { return 0.0 };
    if player.is_none() || damage <= 0.0 || d.starting_item_counts <= 0.0 || max <= 0.0 {
        return 0.0;
    }
    let per_item = max / d.starting_item_counts;
    let items = (if damage < health { damage } else { health } / per_item).floor();
    if items < 1.0 {
        return 0.0;
    }
    let paid = items * per_item;
    give_resources(world, e, &mut d, player, [paid, destroy], [health, max]);
    world.entity_mut(e).insert(d);
    paid
}

/// A dispenser method's body (`f` = its float arguments), inside its Harmony patches when a
/// player gathers.
fn gated(world: &mut World, site: Site, e: Entity, player: Option<Entity>, itemid: i32, f: [f32; 2], body: impl FnOnce(&mut World, [f32; 2])) {
    match player {
        Some(p) => crate::plugins::route::dispenser_gate(world, site, e, p, itemid, f, body),
        None => body(world, f),
    }
}
