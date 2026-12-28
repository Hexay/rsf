//! The end of a wound: `WoundingTick`'s recovery roll (or a large medkit's save), recovery, and
//! the wounded information the player is shown.

use bevy_ecs::prelude::*;

use super::convars;
use super::state::{CombatState, set_any_health, state};
use super::wounded::{INCAPACITATED, WOUNDED, die, has, is_crawling, now, set_flag, since_wounded};
use crate::entity::player::{Player, life};
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;
use crate::rand;
use crate::truth::StringPool;

/// port: BasePlayer.SendWoundedInformation — `CLIENT_GetWoundedInformation(recoveryChance,
/// timeLeft, woundedDuration)` to the player.
#[crate::probe::hit]
pub(super) fn send_wounded_information(world: &mut World, e: Entity) {
    let chance = get_recovery_chance(world, e);
    let d = world
        .get::<CombatState>(e)
        .map_or(0.0, |s| s.wounding.duration);
    let (Some(conn), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let mut args = chance.to_le_bytes().to_vec();
    args.extend(d.to_le_bytes());
    args.extend(d.to_le_bytes());
    let name = world
        .resource::<StringPool>()
        .get("CLIENT_GetWoundedInformation");
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// port: BasePlayer.RPC_KeepAlive — someone else holds the wounded `target` up.
#[crate::probe::hit]
pub fn rpc_keep_alive(world: &mut World, player: Entity, target: Entity) {
    if crate::base::door::can_interact(world, player, false) && player != target && super::wounded::is_wounded(world, target) {
        prolong_wounding(world, target, 10.0);
    }
}

/// port: BasePlayer.ProlongWounding
#[crate::probe::hit]
fn prolong_wounding(world: &mut World, e: Entity, delay: f32) {
    use crate::math::mathf::{max, min};
    if crate::entity::player_flags::is_restrained(world, e) {
        return;
    }
    let since = super::wounded::since_wounded(world, e);
    if let Some(mut s) = world.get_mut::<CombatState>(e) {
        let d = s.wounding.duration;
        s.wounding.duration = max(d, min(since + delay, d + delay));
    }
    send_wounded_information(world, e);
}

/// port: BasePlayer.GetRecoveryChance — 1 with a large medkit in the belt (not after a fall).
#[crate::probe::hit]
fn get_recovery_chance(world: &World, e: Entity) -> f32 {
    if belt_medkit(world, e).is_some() && !by_fall(world, e) {
        return 1.0;
    }
    recovery_chance(world, e)
}

/// port: BasePlayer.CalculateRecoveryChance — the food bonus from calories and hydration, or the
/// overfed chance.
#[crate::probe::hit]
fn recovery_chance(world: &World, e: Entity) -> f32 {
    let base = if has(world, e, INCAPACITATED) {
        convars::INCAPACITATED_RECOVER_CHANCE
    } else {
        convars::WOUNDED_RECOVER_CHANCE
    };
    let m = world.get::<super::metabolism::Metabolism>(e).cloned().unwrap_or_default();
    let food = (m.hydration.fraction() + m.calories.fraction()) / 2.0;
    let bonus = crate::math::mathf::lerp(0.0, convars::WOUNDED_MAX_FOOD_AND_WATER_BONUS, food);
    let overfed = m.calories.overfill_fraction() * convars::WOUNDED_MAX_OVERFED_CHANCE;
    (base + bonus).max(overfed).clamp(0.0, 1.0)
}

fn by_fall(world: &World, e: Entity) -> bool {
    world.get::<CombatState>(e).is_some_and(|s| s.wounding.by_fall)
}

/// `inventory.containerBelt.FindItemByItemID(largemedkit)`.
fn belt_medkit(world: &World, e: Entity) -> Option<u64> {
    let id = world.resource::<crate::truth::ItemDefinitions>().by_name("largemedkit")?.itemid;
    let inv = world.get::<crate::entity::inventory::PlayerInventory>(e)?;
    let belt = inv.containers.0.get(crate::item::moves::BELT)?;
    belt.items.iter().find(|i| i.itemid == id).map(|i| i.uid)
}

/// port: BasePlayer.WoundingTick — after `woundedDuration` the recovery roll, else a fall's
/// death, else a large medkit in the belt is used up to recover, else death; otherwise again in
/// a second, a swimming crawler incapacitated.
#[crate::probe::hit]
pub fn wounding_tick(world: &mut World, e: Entity) {
    if world
        .get::<Player>(e)
        .is_none_or(|p| p.lifestate == life::DEAD)
    {
        return;
    }
    let d = world
        .get::<CombatState>(e)
        .map_or(0.0, |s| s.wounding.duration);
    if convars::WOUND_FOREVER || since_wounded(world, e) < d {
        if is_crawling(world, e) && crate::entity::standing::is_swimming(world, e) {
            super::wounded::go_to_incapacitated(world, e);
        }
        let t = now(world) + 1.0;
        state(world, e).wounding.next_tick = Some(t);
        return;
    }
    state(world, e).wounding.next_tick = None;
    let chance = recovery_chance(world, e);
    let roll = rand::value(world, "BasePlayer.WoundingTick");
    rand::end_call(world, "BasePlayer.WoundingTick");
    if roll < chance {
        return recover_from_wounded(world, e);
    }
    if let Some(uid) = belt_medkit(world, e).filter(|_| !by_fall(world, e)) {
        crate::building::pay::use_item(world, e, uid);
        return recover_from_wounded(world, e);
    }
    die(world, e, None);
}

/// port: BasePlayer.RecoverFromWounded — a crawler gets 2–6 health plus what it healed.
#[crate::probe::hit]
fn recover_from_wounded(world: &mut World, e: Entity) {
    if crate::plugins::world_hooks::single(world, rsf_plugins::Hook::OnPlayerRecover, e) {
        return;
    }
    if is_crawling(world, e) {
        let h = rand::range(world, "BasePlayer.RecoverFromWounded", 2.0, 6.0);
        rand::end_call(world, "BasePlayer.RecoverFromWounded");
        let healed = world
            .get::<CombatState>(e)
            .map_or(0.0, |s| s.wounding.healing_while_crawling);
        set_any_health(world, e, h + healed);
    }
    state(world, e).wounding.healing_while_crawling = 0.0;
    set_flag(world, e, WOUNDED, false);
    set_flag(world, e, INCAPACITATED, false);
    crate::entity::colliders::refresh_player_collider(world, e);
    crate::plugins::world_hooks::single(world, rsf_plugins::Hook::OnPlayerRecovered, e);
}

/// port: BasePlayer.StopWounded — `RecoverFromWounded` and the tick cancelled.
#[crate::probe::hit]
pub fn stop_wounded(world: &mut World, e: Entity) {
    if has(world, e, WOUNDED) {
        recover_from_wounded(world, e);
        state(world, e).wounding.next_tick = None;
    }
}
