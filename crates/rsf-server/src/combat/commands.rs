//! The caller's own life from the console: `kill`, `injure`, `recover` (ConVar.Global).

use bevy_ecs::prelude::*;

use super::hit::HitInfo;
use super::state::{CombatState, is_dead, state};
use super::{convars, damage, wounded};
use crate::entity::player::{Player, flags, life};

/// `BasePlayer.MarkSuicide`'s cooldown.
const SUICIDE_COOLDOWN: f32 = 60.0;

/// `HitInfo.Init(ply, ply, Suicide, 1000, position)` with `UseProtection` off.
fn suicide_hit(world: &World, player: Entity) -> HitInfo {
    let at = crate::entity::bounds::position(world, player).unwrap_or(rsf_physics::Vec3::ZERO);
    let mut hit = HitInfo::new_damage(Some(player), player, damage::SUICIDE, 1000.0, at, at);
    hit.use_protection = false;
    hit
}

/// `player.Hurt(1000, Suicide, player, useProtection: false)`.
pub fn suicide(world: &mut World, player: Entity) {
    let mut hit = suicide_hit(world, player);
    super::player::hurt(world, player, &mut hit);
}

fn echo(world: &mut World, player: Entity, msg: &str) {
    crate::entity::rpc::raw_command(world, player, &format!("echo {msg}"));
}

/// port: ConVar.Global.sleep — not when asleep, spectating or dead.
#[crate::probe::hit]
pub fn sleep(world: &mut World, player: Entity) {
    let awake = |p: &Player| !p.has(flags::SLEEPING) && !p.has(flags::SPECTATING) && p.lifestate != life::DEAD;
    if world.get::<Player>(player).is_some_and(awake) {
        crate::entity::respawn::start_sleeping(world, player);
    }
}

/// port: ConVar.Global.kill — an alive, non-spectating player that `CanSuicide` (admin,
/// developer, or 60 s after its last suicide) takes `Hurt(1000, Suicide, itself)`. No restraints.
#[crate::probe::hit]
pub fn kill(world: &mut World, player: Entity) {
    let Some(p) = world.get::<Player>(player) else {
        return;
    };
    if p.has(flags::SPECTATING) || p.lifestate == life::DEAD {
        return;
    }
    let admin = p.has(flags::IS_ADMIN) || p.has(flags::IS_DEVELOPER);
    let now = crate::sim::realtime(world);
    let next = world.get::<CombatState>(player).map_or(f32::NEG_INFINITY, |s| s.next_suicide);
    if !admin && now <= next {
        return echo(world, player, "You can't suicide again so quickly, wait a while");
    }
    suicide(world, player);
    if is_dead(world, player) {
        state(world, player).next_suicide = now + SUICIDE_COOLDOWN;
    }
}

/// port: ConVar.Global.InjurePlayer — a crawler goes to incapacitated, anyone else
/// `BecomeWounded` with a suicide hit; not while incapacitated, asleep or mounted.
#[crate::probe::hit]
pub fn injure(world: &mut World, player: Entity) {
    let Some(p) = world.get::<Player>(player) else {
        return;
    };
    if p.lifestate == life::DEAD {
        return;
    }
    let blocked = p.has(wounded::INCAPACITATED)
        || p.has(flags::SLEEPING)
        || world.get::<crate::vehicle::mount::Mounted>(player).is_some();
    if !convars::WOUNDING_ENABLED || blocked {
        return echo(world, player, "Can't go to wounded state right now.");
    }
    if wounded::is_crawling(world, player) {
        wounded::go_to_incapacitated(world, player);
    } else {
        let hit = suicide_hit(world, player);
        wounded::become_wounded(world, player, Some(&hit));
    }
}

/// port: ConVar.Global.RecoverPlayer — `StopWounded` for a live player.
#[crate::probe::hit]
pub fn recover(world: &mut World, player: Entity) {
    if world.get::<Player>(player).is_some_and(|p| p.lifestate != life::DEAD) {
        wounded::stop_wounded(world, player);
    }
}
