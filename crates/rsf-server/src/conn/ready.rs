//! `Ready`: research/08 §3 step 7.

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleReplicatedVars, Payload, Ready};

use super::replicated::ReplicatedVars;
use super::{ConnState, connection, connection_mut, kick};
use crate::entity::loading::send_respawn_options;
use crate::entity::player::{PlayerIdentity, spawn_player_sleeping};
use crate::entity::respawn::spawn_new_player;
use crate::net::{ConnId, Outbox, SendInfo};

/// port: ServerMgr.ClientReady — only in Welcoming, checked before the read; client info,
/// Connected, `SpawnPlayerSleeping` or else `SpawnNewPlayer`, `SendRespawnOptions`, then the
/// replicated convars.
#[crate::probe::hit]
pub fn client_ready(world: &mut World, conn: ConnId, data: &[u8]) {
    let Some(c) = connection(world, conn) else {
        return;
    };
    if c.state != ConnState::Welcoming {
        return kick(world, conn, "Invalid connection state");
    }
    let Ok(Ready(ready)) = Ready::decode(data) else {
        return kick(world, conn, "Invalid Packet: Client Ready");
    };
    for i in ready.client_info {
        let Some(name) = i.name else { continue };
        let value = i.value.unwrap_or_default();
        crate::plugins::set_info(world, conn, &name, &value);
        if let Some(mut c) = connection_mut(world, conn) {
            c.info.insert(name, value);
        }
    }
    let Some(mut c) = connection_mut(world, conn) else {
        return;
    };
    c.global_networking = ready.global_networking;
    c.state = ConnState::Connected;
    let who = PlayerIdentity {
        userid: c.user.userid,
        name: c.user.username.clone(),
        auth_level: c.auth_level,
        global_networking: c.global_networking,
    };
    // Analytics.Azure.OnPlayerConnected's EventRecord guid: see determinism::det_ids
    crate::determinism::det_ids::next_guid(world);
    let player = match spawn_player_sleeping(world, conn, &who) {
        Some(p) => p,
        None => spawn_new_player(world, conn, who),
    };
    send_respawn_options(world, player);
    crate::clans::player::load_clan_info(world, player);
    send_replicated_vars(world, conn);
}

/// port: ServerMgr.SendReplicatedVars(Connection)
#[crate::probe::hit]
pub fn send_replicated_vars(world: &mut World, conn: ConnId) {
    let vars = ConsoleReplicatedVars(world.resource::<ReplicatedVars>().0.clone());
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &vars, SendInfo::RELIABLE);
}
