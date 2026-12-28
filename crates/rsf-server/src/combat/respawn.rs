//! Coming back: the `respawn` console command (ConVar.Global.respawn), RespawnAt's combat part
//! and the dead player's `RespawnInformation`. Spawn points are `entity::respawn`'s (no sleeping
//! bags yet).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::RespawnInformation;

use super::convars::SKIP_DEATH_SCREEN_FADE;
use super::state::{CombatState, state};
use super::{metabolism, wounded};
use crate::entity::NetworkDirty;
use crate::entity::player::{Player, life};
use crate::sim::SimTime;

/// `BasePlayer.MarkRespawn`'s default delay.
const RESPAWN_DELAY: f32 = 5.0;

/// port: ConVar.Global.respawn — an alive player gets a network update; a dead one respawns
/// unless it did within 5 s ("You can't respawn again so quickly, wait a while").
#[crate::probe::hit]
pub fn console_respawn(world: &mut World, player: Entity) {
    let Some(dead) = world
        .get::<Player>(player)
        .map(|p| p.lifestate == life::DEAD)
    else {
        return;
    };
    if !dead {
        world.entity_mut(player).insert(NetworkDirty);
        return;
    }
    let now = crate::sim::realtime(world);
    if now
        <= world
            .get::<CombatState>(player)
            .map_or(f32::NEG_INFINITY, |s| s.next_respawn)
    {
        let line = "echo You can't respawn again so quickly, wait a while";
        crate::entity::rpc::raw_command(world, player, line);
        return;
    }
    state(world, player).next_respawn = now + RESPAWN_DELAY;
    crate::entity::respawn::respawn(world, player);
}

/// port: BasePlayer.RespawnAt (the damage part) — Wounded / Incapacitated / DisplaySash cleared,
/// `StopWounded`, `ResetWoundingVars`, `metabolism.Reset` + full snapshot, and the new life's
/// `timeBorn`.
#[crate::probe::hit]
pub fn on_respawn_at(world: &mut World, e: Entity) {
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.set(wounded::WOUNDED, false);
        p.set(wounded::INCAPACITATED, false);
        p.set(crate::entity::sash::DISPLAY_SASH, false);
    }
    wounded::stop_wounded(world, e);
    if world.get::<CombatState>(e).is_some() {
        wounded::reset_wounding_vars(world, e);
    }
    let userid = world.get::<Player>(e).map(|p| p.userid);
    if let Some(userid) = userid {
        super::pins::forget_wound(world, userid);
    }
    metabolism::reset(world, e);
    crate::modifiers::on_respawn(world, e);
    if let Some([calories, hydration]) = userid.and_then(|u| super::pins::take_start_metabolism(world, u)) {
        let mut m = crate::metabolism::get_mut(world, e);
        m.calories.value = calories;
        m.hydration.value = hydration;
    }
    let now = crate::clocks::reads::life_start(world, userid.unwrap_or(0));
    if let Some(mut p) = world.get_mut::<Player>(e)
        && let Some(s) = p.life_story.as_mut()
    {
        s.time_born = now;
    }
    let id = match crate::determinism::det_ids::next_guid(world) {
        Some(g) => RespawnId(g.to_string_n()),
        None => RespawnId::new(userid.unwrap_or(0), world.resource::<SimTime>()),
    };
    world.entity_mut(e).insert(id);
}

/// `BasePlayer.respawnId`, saved to disk only: RespawnAt's `Guid.NewGuid().ToString("N")`. Lockstep:
/// det mode's guid; otherwise a hash of the player and the moment (replays stay deterministic;
/// vanilla's is random).
#[derive(Component, Debug, Clone)]
pub struct RespawnId(pub String);

impl RespawnId {
    fn new(userid: u64, time: &SimTime) -> Self {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        let h = BuildHasherDefault::<DefaultHasher>::default();
        let nanos = time.now.as_nanos() as u64;
        Self(format!("{:016x}{:016x}", h.hash_one((userid, nanos)), h.hash_one((nanos, userid, time.frame))))
    }
}

/// port: BasePlayer.SendRespawnOptions' message — the bags (`base::respawn`) and shelters, no
/// Nexus; a dead player's previous life and `fadeIn` (died within 5 s).
#[crate::probe::hit]
pub fn respawn_information(world: &mut World, e: Entity) -> RespawnInformation {
    let mut msg = RespawnInformation::default();
    if let Some(user) = world.get::<Player>(e).map(|p| p.userid) {
        msg.spawn_options = crate::base::respawn::spawn_options(world, user);
        msg.shelter_positions = crate::deployable::small::legacy_shelter::positions(world, user);
    }
    if world
        .get::<Player>(e)
        .is_some_and(|p| p.lifestate == life::DEAD)
    {
        let prev = world
            .get::<CombatState>(e)
            .and_then(|s| s.previous_life.clone());
        let now = crate::persist::epoch_now(world);
        msg.fade_in = !SKIP_DEATH_SCREEN_FADE
            && prev
                .as_ref()
                .is_some_and(|l| l.time_died + 5 > now);
        msg.previous_life = prev.map(Box::new);
    }
    msg
}
