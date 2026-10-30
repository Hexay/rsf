//! `BaseMission`'s valid-state broadcast (`Client_ReceiveValidMissionStates`), the part a join
//! and a respawn show: the providers' missions and whether each can be accepted. The providers
//! (monument NPCs: `NPCMissionProvider`), their conversation data and the validity checks
//! (position generators, objectives, game mode) are not ported; the replay pins vanilla's list
//! (`rsf.pins` `missions`). Without it nothing is sent — gotcha: vanilla always has providers, and
//! with none it would answer only inside the cooldown, with an empty list.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{MissionAcceptState, MissionAcceptStatesList};

use crate::entity::player::{Player, flags};
use crate::entity::rpc_server::calls_per_second;
use crate::gather::pins::SpawnPins;
use crate::sim::SimTime;

/// `BasePlayer.Server_RequestValidMissionsUpdate` (`FromOwner`, `CallsPerSecond(1)`).
pub const SERVER_REQUEST_VALID_MISSIONS_UPDATE: u32 = 3_637_080_058;
/// `basemission.missionvalidstateworkqueuecooldown`, `basemission.missionpervalidstatecooldown`.
const QUEUE_COOLDOWN: f32 = 3.0;
const PER_STATE_COOLDOWN: f32 = 3.0;

#[derive(Debug, Clone, Copy)]
struct State {
    provider: u64,
    mission: u32,
    valid: bool,
    updated: f32,
}

/// `BaseMission`'s statics: `server_missionInstanceValidStates` (insertion order),
/// `validStatesToProcess`, `playersRequestingValidStatesUpdate`, `lastServerValidMissionsUpdateTime`.
#[derive(Resource, Debug, Clone)]
pub struct Missions {
    /// Every provider's missions in `NPCTalking.serverMissionProviders` order, with the validity
    /// vanilla computed.
    catalog: Vec<State>,
    states: Vec<State>,
    pending: Vec<usize>,
    waiters: Vec<Entity>,
    last_queue: f32,
}

impl Missions {
    /// From the pins' `[provider, mission, canAccept]` rows; `None` when there are none.
    pub fn from_pins(rows: &[[u64; 3]]) -> Option<Self> {
        let catalog: Vec<State> = rows
            .iter()
            .map(|&[provider, mission, ok]| State { provider, mission: mission as u32, valid: ok != 0, updated: 0.0 })
            .collect();
        // Gotcha: vanilla's server ran long before anyone joined, so the first request always
        // starts the queue; 0 (the C# default) would answer it from an empty table.
        (!catalog.is_empty()).then(|| Self { catalog, states: Vec::new(), pending: Vec::new(), waiters: Vec::new(), last_queue: f32::NEG_INFINITY })
    }
}

/// The RPC: rate-limited, then [`player_requested_update`].
pub fn rpc_request(world: &mut World, player: Entity) {
    if calls_per_second(world, player, SERVER_REQUEST_VALID_MISSIONS_UPDATE, 1) {
        player_requested_update(world, player);
    }
}

/// port: BaseMission.PlayerRequestedValidStatesUpdate — wait for a running queue; start one
/// when the last started `QUEUE_COOLDOWN` ago (the states go out once it is done); else the
/// current states at once.
pub fn player_requested_update(world: &mut World, player: Entity) {
    let now = world.resource::<SimTime>().seconds();
    if !world.contains_resource::<Missions>()
        && let Some(m) = world.get_resource::<SpawnPins>().and_then(|p| Missions::from_pins(&p.missions))
    {
        world.insert_resource(m);
    }
    let Some(mut m) = world.get_resource_mut::<Missions>() else {
        return;
    };
    if !m.pending.is_empty() {
        if !m.waiters.contains(&player) {
            m.waiters.push(player);
        }
        return;
    }
    if now - m.last_queue > QUEUE_COOLDOWN {
        m.last_queue = now;
        if !m.waiters.contains(&player) {
            m.waiters.push(player);
        }
        start_queue(&mut m, now);
    } else {
        send_valid_states(world, player);
    }
}

/// port: BaseMission.Server_StartMissionValidStateWorkQueue — every mission whose state is
/// missing or older than `PER_STATE_COOLDOWN`.
fn start_queue(m: &mut Missions, now: f32) {
    for (i, c) in m.catalog.iter().enumerate() {
        let stale = m
            .states
            .iter()
            .find(|s| s.provider == c.provider && s.mission == c.mission)
            .is_none_or(|s| now - s.updated > PER_STATE_COOLDOWN);
        if stale && !m.pending.contains(&i) {
            m.pending.push(i);
        }
    }
}

/// port: BaseMission.UpdateMissionValidStateWorkQueue — the queue's jobs run on the next frame
/// (its 0.1 ms budget fits vanilla's few missions: they answer one frame after the request);
/// each stores its state (`Server_UpdateMissionValidState`), and the last one sends the table to
/// every waiting player still connected and awake (`Server_SendValidMissionStatesIfWorkQueueComplete`).
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let Some(mut m) = world.get_resource_mut::<Missions>() else {
        return;
    };
    if m.pending.is_empty() {
        return;
    }
    for i in std::mem::take(&mut m.pending) {
        let c = State { updated: now, ..m.catalog[i] };
        match m.states.iter_mut().find(|s| s.provider == c.provider && s.mission == c.mission) {
            Some(s) => *s = c,
            None => m.states.push(c),
        }
    }
    for p in std::mem::take(&mut m.waiters) {
        let ready = world
            .get::<Player>(p)
            .is_some_and(|pl| pl.owner.is_some() && !pl.has(flags::SLEEPING));
        if ready {
            send_valid_states(world, p);
        }
    }
}

/// port: BasePlayer.Server_SendValidMissionStates
fn send_valid_states(world: &mut World, player: Entity) {
    let Some(m) = world.get_resource::<Missions>() else {
        return;
    };
    let list = MissionAcceptStatesList {
        mission_accept_states: m
            .states
            .iter()
            .map(|s| MissionAcceptState { provider_net_id: NetworkableId(s.provider), mission_id: s.mission, can_accept: s.valid })
            .collect(),
    };
    let args = match list.to_bytes() {
        Ok(b) => b,
        Err(e) => return tracing::error!("encoding MissionAcceptStatesList: {e}"),
    };
    super::rpc_to_player(world, player, player, "Client_ReceiveValidMissionStates", args);
}
