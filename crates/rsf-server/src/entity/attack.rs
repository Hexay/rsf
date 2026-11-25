//! `AttackEntity`: the server's attack clock on each held weapon (`nextAttackTime`), and the
//! owner's desync it forgives.

use bevy_ecs::prelude::*;

use super::player::Player;
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `antihack.maxdesync`.
pub const MAX_DESYNC: f32 = 0.8;

/// `AttackEntity.nextAttackTime` (sim seconds; starts at −∞).
#[derive(Component, Debug, Clone, Copy)]
pub struct AttackCooldown {
    pub next_attack_time: f32,
}

/// On an owner whose weapons' `nextAttackTime` runs on lockstep's `Time.time`
/// (`determinism::start::time`) instead of the sim clock: live NPC brains, which think on it.
#[derive(Component, Debug, Clone, Copy)]
pub struct LockstepAttackClock;

/// `Time.time` for `owner`'s attack clock.
pub fn attack_time(world: &World, owner: Option<Entity>) -> f32 {
    if owner.is_some_and(|o| world.get::<LockstepAttackClock>(o).is_some()) {
        crate::determinism::start::time(world)
    } else {
        world.resource::<SimTime>().seconds()
    }
}

impl Default for AttackCooldown {
    fn default() -> Self {
        Self {
            next_attack_time: f32::NEG_INFINITY,
        }
    }
}

/// port: AttackEntity.CalculateCooldownTime (server, scaled time, catch-up) — the next attack
/// time after a `cooldown`, forgiving the owner's desync and one frame.
#[crate::probe::hit]
pub fn calculate_cooldown_time(next: f32, cooldown: f32, now: f32, desync: f32, frame: f32) -> f32 {
    let tolerance = 0.1 + cooldown * 0.1 + desync + frame;
    if next < 0.0 {
        (now + cooldown - tolerance).max(0.0)
    } else if now - next <= tolerance {
        (next + cooldown).min(now + cooldown)
    } else {
        (next + cooldown).max(now + cooldown - tolerance)
    }
}

/// port: BasePlayer.desyncTimeClamped — `min(max(timeSinceLastTick - deltaTime, 0), maxdesync)`.
#[crate::probe::hit]
pub fn desync_clamped(world: &World, player: Option<Entity>) -> Option<f32> {
    let raw = desync_raw(world, player?)?;
    Some(raw.min(MAX_DESYNC))
}

/// port: BasePlayer.get_desyncTimeRaw —the frame's cached value (`Player::desync_time_raw`).
#[crate::probe::hit]
pub fn desync_raw(world: &World, player: Entity) -> Option<f32> {
    Some(world.get::<Player>(player)?.desync_time_raw)
}

/// port: BasePlayer.GatherPlayersToUpdate's `desyncTimeRaw = max(timeSinceLastTick - deltaTime, 0)`.
#[crate::probe::hit]
pub fn cache_desync(world: &mut World, player: Entity) {
    let (now, delta) = {
        let t = world.resource::<SimTime>();
        (t.seconds(), t.delta)
    };
    if let Some(mut p) = world.get_mut::<Player>(player) {
        let since = p.last_tick_time.map_or(0.0, |t| now - t);
        p.desync_time_raw = (since - delta).max(0.0);
    }
}

/// port: AttackEntity.StartAttackCooldown
#[crate::probe::hit]
pub fn start_attack_cooldown(
    world: &mut World,
    weapon: Entity,
    owner: Option<Entity>,
    cooldown: f32,
) {
    let delta = world.resource::<SimTime>().delta;
    // An ownerless weapon's desync is 0.1 (CalculateCooldownTime); an NPC owner never ticks: 0.
    let desync = owner.map_or(0.1, |o| desync_clamped(world, Some(o)).unwrap_or(0.0));
    let next = world
        .get::<AttackCooldown>(weapon)
        .copied()
        .unwrap_or_default()
        .next_attack_time;
    let next = calculate_cooldown_time(next, cooldown, attack_time(world, owner), desync, delta);
    world.entity_mut(weapon).insert(AttackCooldown {
        next_attack_time: next,
    });
}

/// port: AttackEntity.OnHeldChanged — deploying or holstering a weapon restarts its clock at
/// `deployDelay × 0.9`.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, weapon: Entity, owner: Option<Entity>) {
    if crate::populate::rejoin::take_first_hold(world, owner) {
        return;
    }
    let deploy = world
        .get::<super::Networkable>(weapon)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| {
            let gun = p.fields.projectile.as_ref().map(|g| g.deploy_delay);
            let thrown = p.fields.weapon.thrown.as_ref().map(|t| t.deploy_delay);
            let medical = p.fields.medical.map(|m| m.deploy_delay);
            p.fields.melee.as_ref().map(|m| m.deploy_delay).or(gun).or(thrown).or(medical)
        });
    if let Some(d) = deploy {
        start_attack_cooldown(world, weapon, owner, d * 0.9);
    }
}

/// port: AttackEntity.ResetAttackCooldown
#[crate::probe::hit]
pub fn reset_attack_cooldown(world: &mut World, weapon: Entity) {
    world.entity_mut(weapon).insert(AttackCooldown::default());
}

/// port: AttackEntity.HasAttackCooldown
#[crate::probe::hit]
pub fn has_attack_cooldown(world: &World, weapon: Entity) -> bool {
    let now = attack_time(world, super::held::owner_player(world, weapon));
    world
        .get::<AttackCooldown>(weapon)
        .is_some_and(|c| now < c.next_attack_time)
}
