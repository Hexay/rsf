//! The Housekeeping schedule (1 Hz).

use bevy_ecs::prelude::*;

use super::{Connections, kick_player};
use crate::config::ServerConfig;
use crate::entity::player::{Player, flags, life};
use crate::sim::SimTime;

/// port: BasePlayer.ServerKickUnresponsivePlayers — an entered, alive player with no Tick for
/// `server.playertimeout`. Before its first Tick `timeSinceLastTick` is 0 [inferred], so a
/// player that never ticks is not kicked here.
#[crate::probe::hit]
pub fn kick_unresponsive(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let timeout = world
        .resource::<ServerConfig>()
        .player_timeout
        .as_secs_f32();
    let mut stale: Vec<_> = world
        .query::<&Player>()
        .iter(world)
        .filter(|p| !p.has(flags::RECEIVING_SNAPSHOT) && p.lifestate == life::ALIVE)
        .filter(|p| p.last_tick_time.is_some_and(|t| now - t > timeout))
        .filter_map(|p| p.owner)
        .collect();
    stale.sort();
    for conn in stale {
        kick_player(world, conn,"Unresponsive");
    }
}

/// The entity layer's kicks (AntiHack), carried out the frame they were asked for.
pub fn apply_pending_kicks(world: &mut World) {
    let Some(mut k) = world.get_resource_mut::<crate::entity::antihack::PendingKicks>() else {
        return;
    };
    let list = std::mem::take(&mut k.0);
    for (conn, reason) in list {
        kick_player(world, conn,&reason);
    }
}

pub fn log_status(connections: Res<Connections>, players: Query<&Player>, time: Res<SimTime>) {
    let t = time.seconds();
    // Every 60 s is enough for a log line; the schedule is 1 Hz.
    if (t as u64).is_multiple_of(60) {
        tracing::info!(
            "{:.0}s: {} connections, {} players",
            t,
            connections.0.len(),
            players.iter().count()
        );
    }
}
