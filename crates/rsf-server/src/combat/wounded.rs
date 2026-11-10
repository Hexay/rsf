//! A player at 0 health: `BasePlayer.Die` (drop the active item, then wound instead of dying when
//! eligible), the wounded states (crawling, incapacitated), `WoundingTick` with its recovery
//! roll, and the immortality right after being downed.

use bevy_ecs::prelude::*;

use super::convars;
use super::damage;
use super::hit::HitInfo;
use super::hurt::weapon_is;
use super::skeleton::is_headshot;
use super::state::{CombatState, set_any_health, state};
use crate::entity::player::{Player, flags, life};
use crate::entity::{NetworkDirty, Networkable, rpc};
use crate::net::Outbox;
use crate::rand;
use crate::sim::SimTime;
use crate::truth::StringPool;

/// `BasePlayer.PlayerFlags.Wounded` / `Incapacitated`.
pub const WOUNDED: i32 = 0x40;
pub const INCAPACITATED: i32 = 0x80000;

fn has(world: &World, e: Entity, flag: i32) -> bool {
    world.get::<Player>(e).is_some_and(|p| p.has(flag))
}

fn set_flag(world: &mut World, e: Entity, flag: i32, on: bool) {
    if let Some(mut p) = world.get_mut::<Player>(e)
        && p.has(flag) != on
    {
        p.set(flag, on);
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: BasePlayer.IsWounded
pub fn is_wounded(world: &World, e: Entity) -> bool {
    has(world, e, WOUNDED)
}

/// port: BasePlayer.IsCrawling — wounded, not incapacitated.
pub fn is_crawling(world: &World, e: Entity) -> bool {
    has(world, e, WOUNDED) && !has(world, e, INCAPACITATED)
}

fn now(world: &World) -> f32 {
    world.resource::<SimTime>().seconds()
}

fn since_wounded(world: &World, e: Entity) -> f32 {
    let started = world.get::<CombatState>(e).and_then(|s| s.wounding.started).or_else(|| {
        let userid = world.get::<Player>(e)?.userid;
        super::pins::wounded_before(world, userid)
    });
    started.map_or(f32::INFINITY, |t| now(world) - t)
}

/// port: BasePlayer.WoundingCausingImmortality — the first 0.25 s after being downed, except
/// to fall damage.
fn wounding_causing_immortality(world: &World, e: Entity, info: Option<&HitInfo>) -> bool {
    has(world, e, WOUNDED)
        && since_wounded(world, e) <= 0.25
        && info.is_none_or(|i| i.damage_types.majority() != damage::FALL)
}

/// port: BasePlayer.IsImmortalTo — no vehicles or tutorials.
pub fn is_immortal_to(world: &World, e: Entity, info: &HitInfo) -> bool {
    crate::entity::player::is_god(world, e) || wounding_causing_immortality(world, e, Some(info))
}

/// port: BasePlayer.CheckDeathCondition — `metabolism.ShouldDie` (health ≤ 0).
pub fn check_death_condition(world: &mut World, e: Entity, info: &HitInfo) {
    let dead = world
        .get::<Player>(e)
        .is_none_or(|p| p.lifestate == life::DEAD);
    let health = world.get::<Player>(e).map_or(0.0, |p| p.health);
    if !dead && health <= 0.0 {
        die(world, e, Some(info));
    }
}

/// port: BasePlayer.Die — the active item drops (`PlayerBelt.DropActive`), then
/// `WoundInsteadOfDying`, else `BaseCombatEntity.Die` → `OnDied` (no sleeping bags yet).
pub fn die(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    if world
        .get::<Player>(e)
        .is_none_or(|p| p.lifestate == life::DEAD)
    {
        return;
    }
    super::death::drop_active(world, e);
    if let Some(info) = info.filter(|i| eligible_for_wounding(world, e, i)) {
        become_wounded(world, e, Some(info));
        return;
    }
    base_die(world, e, info);
}

/// port: BaseCombatEntity.Die (`BasePlayer.Die`'s `base.Die`) — health 0, lifestate Dead, `OnDied`.
#[crate::probe::port(this = e)]
fn base_die(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    set_any_health(world, e, 0.0);
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.lifestate = life::DEAD;
    }
    super::death::on_died(world, e, info);
}

/// port: BasePlayer.EligibleForWounding — awake, unmounted, not re-wounded within
/// `server.rewounddelay`, in no hurt trigger; a melee hit always, a gun's unless a headshot, else
/// by the majority damage type (no game modes or NPC attackers).
fn eligible_for_wounding(world: &World, e: Entity, info: &HitInfo) -> bool {
    if !convars::WOUNDING_ENABLED || has(world, e, WOUNDED) || has(world, e, flags::SLEEPING) {
        return false;
    }
    if world.get::<crate::vehicle::mount::Mounted>(e).is_some() {
        return false;
    }
    if since_wounded(world, e) < convars::REWOUND_DELAY || crate::vehicle::hurt::in_hurt_trigger(world, e) {
        return false;
    }
    if weapon_is(world, info, "BaseMelee") {
        return true;
    }
    if weapon_is(world, info, "BaseProjectile") {
        return !is_headshot(world, info);
    }
    matches!(
        info.damage_types.majority(),
        damage::FALL
            | damage::BITE
            | damage::BLEEDING
            | damage::HUNGER
            | damage::THIRST
            | damage::POISON
    )
}

/// port: BasePlayer.BecomeWounded — a fall (or `crawlingenabled` off) incapacitates, anything
/// else crawls; already crawling → incapacitated.
pub fn become_wounded(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    if has(world, e, WOUNDED) {
        return;
    }
    let fall = info.is_some_and(|i| i.damage_types.majority() == damage::FALL);
    if is_crawling(world, e) {
        state(world, e).wounding.by_fall |= fall;
        return go_to_incapacitated(world, e);
    }
    state(world, e).wounding.by_fall = fall;
    if fall || !convars::CRAWLING_ENABLED {
        go_to_incapacitated(world, e);
    } else {
        go_to_crawling(world, e);
    }
}

/// port: BasePlayer.GoToCrawling — health `Random.Range(int crawlingminimumhealth, int
/// crawlingmaximumhealth)`, bleeding stopped, 40–50 s.
fn go_to_crawling(world: &mut World, e: Entity) {
    let (min, max) = (convars::CRAWLING_MIN_HEALTH, convars::CRAWLING_MAX_HEALTH);
    let h = rand::range_int(world, "BasePlayer.GoToCrawling", min, max);
    set_any_health(world, e, h as f32);
    super::metabolism::set_bleeding(world, e, 0.0);
    state(world, e).wounding.healing_while_crawling = 0.0;
    wounded_start_shared(world, e);
    start_wounded_tick(world, e, 40, 50);
    send_wounded_information(world, e);
    crate::entity::network::send_network_update_immediate(world, e);
    crate::entity::colliders::refresh_player_collider(world, e);
}

/// port: BasePlayer.GoToIncapacitated — health 2–6, `ServerFall`, 10–25 s.
pub(super) fn go_to_incapacitated(world: &mut World, e: Entity) {
    if !has(world, e, WOUNDED) {
        wounded_start_shared(world, e);
    }
    let h = rand::range(world, "BasePlayer.GoToIncapacitated", 2.0, 6.0);
    set_any_health(world, e, h);
    super::metabolism::set_bleeding(world, e, 0.0);
    state(world, e).wounding.healing_while_crawling = 0.0;
    set_flag(world, e, INCAPACITATED, true);
    set_flag(world, e, flags::SERVER_FALL, true);
    start_wounded_tick(world, e, 10, 25);
    send_wounded_information(world, e);
    crate::entity::network::send_network_update_immediate(world, e);
    crate::entity::colliders::refresh_player_collider(world, e);
}

/// port: BasePlayer.WoundedStartSharedCode — the `wounded` stat, the Wounded flag (no backpacks
/// to drop yet).
fn wounded_start_shared(world: &mut World, e: Entity) {
    crate::entity::life_story::add_life_stat(world, e, "wounded", 1);
    set_flag(world, e, WOUNDED, true);
}

/// port: BasePlayer.StartWoundedTick — `Random.Range(min, max + 1)` seconds, the first tick 1 s
/// later.
fn start_wounded_tick(world: &mut World, e: Entity, min: i32, max: i32) {
    let d = rand::range_int(world, "BasePlayer.StartWoundedTick", min, max + 1) as f32;
    let t = now(world);
    let mut s = state(world, e);
    s.wounding.duration = d;
    s.wounding.started = Some(t);
    s.wounding.next_tick = Some(t + 1.0);
}

/// port: BasePlayer.SendWoundedInformation — `CLIENT_GetWoundedInformation(recoveryChance,
/// timeLeft, woundedDuration)` to the player.
fn send_wounded_information(world: &mut World, e: Entity) {
    let chance = recovery_chance(world, e);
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

/// port: BasePlayer.CalculateRecoveryChance — the food bonus from calories and hydration, or the
/// overfed chance; no large medkit in the belt (GetRecoveryChance's 1).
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

/// port: BasePlayer.WoundingTick — after `woundedDuration` the recovery roll, else death (no
/// large-medkit save); otherwise again in a second.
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
        let t = now(world) + 1.0;
        state(world, e).wounding.next_tick = Some(t);
        return;
    }
    state(world, e).wounding.next_tick = None;
    let chance = recovery_chance(world, e);
    if rand::value(world, "BasePlayer.WoundingTick") < chance {
        return recover_from_wounded(world, e);
    }
    die(world, e, None);
}

/// port: BasePlayer.RecoverFromWounded — a crawler gets 2–6 health plus what it healed.
fn recover_from_wounded(world: &mut World, e: Entity) {
    if is_crawling(world, e) {
        let h = rand::range(world, "BasePlayer.RecoverFromWounded", 2.0, 6.0);
        let healed = world
            .get::<CombatState>(e)
            .map_or(0.0, |s| s.wounding.healing_while_crawling);
        set_any_health(world, e, h + healed);
    }
    state(world, e).wounding.healing_while_crawling = 0.0;
    set_flag(world, e, WOUNDED, false);
    set_flag(world, e, INCAPACITATED, false);
    crate::entity::colliders::refresh_player_collider(world, e);
}

/// port: BasePlayer.StopWounded — `RecoverFromWounded` and the tick cancelled.
pub fn stop_wounded(world: &mut World, e: Entity) {
    if has(world, e, WOUNDED) {
        recover_from_wounded(world, e);
        state(world, e).wounding.next_tick = None;
    }
}

/// port: BasePlayer.ResetWoundingVars
pub fn reset_wounding_vars(world: &mut World, e: Entity) {
    state(world, e).wounding = Default::default();
}
