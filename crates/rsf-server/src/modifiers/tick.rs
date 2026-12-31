//! `PlayerModifiers.ServerUpdate`: the `server.modifiertickrate` tick that runs the timers down,
//! then `SendChangesToClient`.

use bevy_ecs::prelude::*;
use rsf_proto::Message;

use super::{PlayerModifiers, Type, digestion_compatible, get_mut};
use crate::entity::player::{Player, life};
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::StringPool;

fn now(world: &World) -> f64 {
    f64::from(world.resource::<SimTime>().seconds())
}

fn tick_rate(world: &World) -> f64 {
    world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("server.modifiertickrate"))
        .and_then(|v| v.parse::<f32>().ok())
        .map_or(1.0, f64::from)
}

/// port: BaseModifiers.ResetTicking
#[crate::probe::hit]
pub fn reset_ticking(world: &mut World, player: Entity) {
    let t = now(world);
    let mut m = get_mut(world, player);
    m.last_tick_time = t;
    m.time_since_last_tick = 0.0;
}

/// port: BasePlayer.ConnectedPlayersUpdate.UpdateModifiers — `modifiers.ServerUpdate` of the
/// alive players in game admitted this frame (after `UpdateMetabolism`).
#[crate::probe::hit]
pub fn update_modifiers(world: &mut World, players: &[Entity]) {
    let (t, rate) = (now(world), tick_rate(world));
    for &e in players {
        let alive = world.get::<Player>(e).is_some_and(|p| p.lifestate == life::ALIVE);
        let mut m = get_mut(world, e);
        server_update(&mut m, t, rate, alive);
        send_changes_to_client(world, e);
    }
}

/// `HorseModifiers.ServerInit`'s ResetTicking.
pub fn start_horse(world: &World, m: &mut PlayerModifiers) {
    m.last_tick_time = now(world);
}

/// `HorseModifiers.ServerUpdate`, from the horse's fixed step.
pub fn update_horse(world: &World, m: &mut PlayerModifiers, alive: bool) {
    server_update(m, now(world), tick_rate(world), alive);
}

/// port: BaseModifiers.ServerUpdate (the tick half)
#[crate::probe::hit]
fn server_update(m: &mut PlayerModifiers, now: f64, rate: f64, alive: bool) {
    let delta = now - m.last_tick_time;
    m.last_tick_time = now;
    m.time_since_last_tick += delta;
    if m.time_since_last_tick <= rate {
        return;
    }
    if alive {
        let since = m.time_since_last_tick;
        tick_modifiers(m, since);
    }
    m.time_since_last_tick = 0.0;
}

/// port: BaseModifiers.TickModifiers — last to first; the yields run at the digestion time
/// rate; an expired one (`Duration > 0`) goes.
#[crate::probe::hit]
pub fn tick_modifiers(m: &mut PlayerModifiers, delta: f64) {
    for i in (0..m.all.len()).rev() {
        let kind = m.all[i].kind;
        let rate = if digestion_compatible(kind) { m.get_value(Type::DIGESTION_BOOST_TIME_MOD, 1.0) } else { 1.0 };
        let x = &mut m.all[i];
        x.time_remaining -= delta * f64::from(rate);
        if x.duration > 0.0 && x.time_remaining <= 0.0 {
            m.remove(i);
        }
    }
}

/// port: PlayerModifiers.SendChangesToClient — when dirty, RPC `UpdateModifiers` (the network
/// `Save`) to the player.
#[crate::probe::hit]
fn send_changes_to_client(world: &mut World, e: Entity) {
    let Some(mut m) = world.get_mut::<PlayerModifiers>(e) else { return };
    if !m.dirty {
        return;
    }
    m.dirty = false;
    let msg = super::save::save_of(&m, false);
    let (Some(conn), Some(id)) = (world.get::<Player>(e).and_then(|p| p.owner), world.get::<Networkable>(e).map(|n| n.id)) else {
        return;
    };
    let name = world.resource::<StringPool>().get("UpdateModifiers");
    let args = msg.to_bytes().unwrap_or_default();
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}
