//! A player at 0 health: `BasePlayer.Die` (drop the active item, then wound instead of dying when
//! eligible), the wounded states (crawling, incapacitated) and the immortality right after being
//! downed. Its end (`WoundingTick`): `wound_recovery`.

use bevy_ecs::prelude::*;

use super::convars;
use super::damage;
use super::hit::HitInfo;
use super::hurt::weapon_is;
use super::skeleton::is_headshot;
use super::state::{CombatState, set_any_health, state};
use super::wound_recovery::send_wounded_information;
pub use super::wound_recovery::{stop_wounded, wounding_tick};
use crate::entity::player::{Player, flags, life};
use crate::entity::{NetworkDirty, Networkable};
use crate::rand;
use crate::sim::SimTime;

/// `BasePlayer.PlayerFlags.Wounded` / `Incapacitated`.
pub const WOUNDED: i32 = 0x40;
pub const INCAPACITATED: i32 = 0x80000;

pub(super) fn has(world: &World, e: Entity, flag: i32) -> bool {
    crate::entity::player_flags::get(world, e).is_some_and(|f| f & flag != 0)
}

pub(super) fn set_flag(world: &mut World, e: Entity, flag: i32, on: bool) {
    if let Some(mut p) = world.get_mut::<Player>(e)
        && p.has(flag) != on
    {
        p.set(flag, on);
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: BasePlayer.IsWounded
/// inlines: BasePlayer.HasPlayerFlag
#[crate::probe::hit]
pub fn is_wounded(world: &World, e: Entity) -> bool {
    has(world, e, WOUNDED)
}

/// port: BasePlayer.IsCrawling() — wounded, not incapacitated.
#[crate::probe::hit]
pub fn is_crawling(world: &World, e: Entity) -> bool {
    has(world, e, WOUNDED) && !has(world, e, INCAPACITATED)
}

pub(super) fn now(world: &World) -> f32 {
    world.resource::<SimTime>().seconds()
}

/// `lastWoundedStartTime` (`realtimeSinceStartup`): ours, else a replay's pinned one; `None` = never.
pub(crate) fn wounded_start(world: &World, e: Entity) -> Option<f32> {
    world.get::<CombatState>(e).and_then(|s| s.wounding.started).or_else(|| {
        // TODO(exact): a ResetWoundingVars without forget_wound (RecoverFromWounded) still reads the pin where vanilla reads -inf.
        let userid = world.get::<Player>(e)?.userid;
        super::pins::wounded_before(world, userid)
    })
}

pub(super) fn since_wounded(world: &World, e: Entity) -> f32 {
    crate::emit::live::player::time_since_wounded_started(world, e)
}

/// port: BasePlayer.WoundingCausingImmortality — the first 0.25 s after being downed, except
/// to fall damage.
#[crate::probe::hit]
fn wounding_causing_immortality(world: &World, e: Entity, info: Option<&HitInfo>) -> bool {
    has(world, e, WOUNDED)
        && since_wounded(world, e) <= 0.25
        && info.is_none_or(|i| i.damage_types.majority() != damage::FALL)
}

/// port: BasePlayer.IsImmortalTo — no vehicles or tutorials.
#[crate::probe::hit]
pub fn is_immortal_to(world: &World, e: Entity, info: &HitInfo) -> bool {
    crate::entity::player::is_god(world, e) || wounding_causing_immortality(world, e, Some(info))
}

/// port: BasePlayer.CheckDeathCondition — `metabolism.ShouldDie` (health ≤ 0).
#[crate::probe::hit]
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
#[crate::probe::hit]
pub fn die(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    if world
        .get::<Player>(e)
        .is_none_or(|p| p.lifestate == life::DEAD)
    {
        return;
    }
    if crate::entity::player_stall::in_gesture(world, e) {
        crate::notify::gesture::cancel(world, e);
    }
    let drop = crate::plugins::route::should_drop_active_item(world, e)
        .or_else(|| crate::plugins::interact_hooks::answer_one(world, rsf_plugins::Hook::CanDropActiveItem, e));
    if drop.unwrap_or(true) {
        let velocity = super::death::drop_active_velocity(world);
        let position = crate::entity::bounds::eyes_position(world, e);
        super::death::drop_active(world, e, position, velocity);
    }
    if info.is_some_and(|i| crate::emit::live::player::wound_instead_of_dying(world, e, i)) {
        return;
    }
    if crate::plugins::action_hooks::player_death(world, e, info) {
        return;
    }
    base_die(world, e, info);
}

/// [`base_die_unrouted`] through Harmony routing (`plugins::route::combat_die`).
fn base_die(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    crate::plugins::route::combat_die(world, e, info.and_then(|i| i.initiator), |w| base_die_unrouted(w, e, info));
}

/// port: BaseCombatEntity.Die (`BasePlayer.Die`'s `base.Die`) — health 0, lifestate Dead, `OnDied`.
#[crate::probe::port(this = e)]
pub(crate) fn base_die_unrouted(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    crate::plugins::hooks::entity_death(world, e, info);
    let net = |x: Option<Entity>| x.and_then(|x| world.get::<Networkable>(x)).map_or(0, |n| n.id.0);
    tracing::debug!(
        target: "rsf_server::validate",
        "player died: type {:?} initiator {} weapon {} [player {}]",
        info.map(|i| i.damage_types.majority()),
        net(info.and_then(|i| i.initiator)),
        net(info.and_then(|i| i.weapon)),
        net(Some(e))
    );
    set_any_health(world, e, 0.0);
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.lifestate = life::DEAD;
    }
    crate::missions::tasks::on_killed(world, e, info.and_then(|i| i.initiator));
    super::death::on_died(world, e, info);
}

/// `EligibleForWounding` behind its `CanBeWounded` hook.
pub(crate) fn eligible_hooked(world: &mut World, e: Entity, info: &HitInfo) -> bool {
    crate::plugins::world_hooks::can_be_wounded(world, e, info).unwrap_or_else(|| eligible_for_wounding(world, e, info))
}

/// port: BasePlayer.EligibleForWounding — awake, unmounted, not re-wounded within
/// `server.rewounddelay`, in no hurt trigger; a melee hit always, a gun's unless a headshot, else
/// by the majority damage type (no game modes or NPC attackers).
#[crate::probe::hit]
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
    if world.get::<super::npc_hits::NpcGunHit>(e).is_some() {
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
#[crate::probe::hit]
pub fn become_wounded(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    if has(world, e, WOUNDED) || crate::plugins::world_hooks::player_wound(world, e, info) {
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
#[crate::probe::hit]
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
    rand::end_call(world, "BasePlayer.GoToCrawling");
}

/// port: BasePlayer.GoToIncapacitated — health 2–6, `ServerFall`, 10–25 s.
#[crate::probe::hit]
pub(crate) fn go_to_incapacitated(world: &mut World, e: Entity) {
    if !has(world, e, WOUNDED) {
        wounded_start_shared(world, e);
    }
    let h = rand::range(world, "BasePlayer.GoToIncapacitated", 2.0, 6.0);
    set_any_health(world, e, h);
    super::metabolism::set_bleeding(world, e, 0.0);
    state(world, e).wounding.healing_while_crawling = 0.0;
    set_flag(world, e, INCAPACITATED, true);
    crate::entity::server_fall::set_server_fall(world, e, true);
    start_wounded_tick(world, e, 10, 25);
    send_wounded_information(world, e);
    crate::entity::network::send_network_update_immediate(world, e);
    crate::entity::colliders::refresh_player_collider(world, e);
    rand::end_call(world, "BasePlayer.GoToIncapacitated");
}

/// port: BasePlayer.WoundedStartSharedCode — the `wounded` stat, the Wounded flag (no backpacks
/// to drop yet).
#[crate::probe::hit]
fn wounded_start_shared(world: &mut World, e: Entity) {
    crate::entity::life_story::add_life_stat(world, e, "wounded", 1);
    set_flag(world, e, WOUNDED, true);
}

/// port: BasePlayer.StartWoundedTick — `Random.Range(min, max + 1)` seconds, the first tick 1 s
/// later.
#[crate::probe::hit]
fn start_wounded_tick(world: &mut World, e: Entity, min: i32, max: i32) {
    let d = rand::range_int(world, "BasePlayer.StartWoundedTick", min, max + 1) as f32;
    let t = now(world);
    crate::emit::live::player::apply_wounded_start_time(world, e);
    let mut s = state(world, e);
    s.wounding.duration = d;
    s.wounding.next_tick = Some(t + 1.0);
}

/// port: BasePlayer.ResetWoundingVars
#[crate::probe::hit]
pub fn reset_wounding_vars(world: &mut World, e: Entity) {
    state(world, e).wounding = Default::default();
}
