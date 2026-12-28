//! `BaseMission`'s valid-state broadcast (`Client_ReceiveValidMissionStates`), the part a join
//! and a respawn show: the providers' missions and whether each can be accepted. The providers
//! are the saved monument NPCs (`NPCMissionProvider`) and their missions come from missions.json
//! (`truth::missions`), which also decides validity unless a position generator or a world
//! objective does. Those take vanilla's pinned state (`rsf.pins` `missions`, the whole list for an
//! older dump); unpinned, the generators run (`mission_positions`). With no providers and no pins
//! nothing is sent — gotcha: vanilla always has providers, and with none it would answer only
//! inside the cooldown, with an empty list.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{MissionAcceptState, MissionAcceptStatesList};

use super::mission_positions::MissionWorld;
use super::mission_state::{Candidate, State};
use crate::entity::Networkable;
use crate::entity::player::{Player, flags};
use crate::entity::rpc_server::calls_per_second;
use crate::gather::pins::SpawnPins;
use crate::truth::missions::MissionData;

/// `BasePlayer.Server_RequestValidMissionsUpdate` (`FromOwner`, `CallsPerSecond(1)`).
pub const SERVER_REQUEST_VALID_MISSIONS_UPDATE: u32 = 3_637_080_058;
/// `basemission.missionvalidstateworkqueuecooldown`, `basemission.missionpervalidstatecooldown`.
const QUEUE_COOLDOWN: f32 = 3.0;
const PER_STATE_COOLDOWN: f32 = 3.0;

/// `BaseMission`'s statics: `server_missionInstanceValidStates` (insertion order),
/// `validStatesToProcess`, `playersRequestingValidStatesUpdate`, `lastServerValidMissionsUpdateTime`.
#[derive(Resource, Debug, Clone)]
pub struct Missions {
    /// Every provider's missions in `NPCTalking.serverMissionProviders` order.
    pub(super) catalog: Vec<Candidate>,
    /// Read from truth at the first mission that needs it.
    pub(super) world: Option<MissionWorld>,
    pub(super) states: Vec<State>,
    pending: Vec<usize>,
    waiters: Vec<Entity>,
    last_queue: f32,
    /// `Time.time` at `last_queue`, what the pins' clock maps through (realtime's steps don't invert).
    queued_at: f32,
    /// `queued_at` of the queue before.
    queued_before: f32,
}

impl Missions {
    /// From the pins' `[provider, mission, canAccept]` rows; `None` when there are none.
    pub fn from_pins(rows: &[[u64; 3]]) -> Option<Self> {
        let catalog = rows.iter().map(|&[provider, mission, ok]| Candidate { provider, mission: mission as u32, valid: Some(ok != 0) }).collect();
        Self::new(catalog)
    }

    fn new(catalog: Vec<Candidate>) -> Option<Self> {
        // Gotcha: vanilla's server ran long before anyone joined, so the first request always
        // starts the queue; 0 (the C# default) would answer it from an empty table.
        let never = f32::NEG_INFINITY;
        (!catalog.is_empty()).then(|| Self {
            catalog,
            world: None,
            states: Vec::new(),
            pending: Vec::new(),
            waiters: Vec::new(),
            last_queue: never,
            queued_at: never,
            queued_before: never,
        })
    }

    /// The world's providers (saved NPCs of a provider prefab, in net id order as the save spawns
    /// them: `NPCTalking.serverMissionProviders`) and their missions (missions.json); each one's
    /// validity where no world decides it, else vanilla's pinned one, else left to [`finish_queue`].
    fn from_world(world: &mut World, pins: &[[u64; 3]]) -> Option<Self> {
        let data = world.get_resource::<MissionData>()?.clone();
        let mut providers: Vec<(u64, u32)> = world
            .query_filtered::<&Networkable, With<crate::npc::Npc>>()
            .iter(world)
            .filter(|n| data.providers.contains_key(&n.prefab_id))
            .map(|n| (n.id.0, n.prefab_id))
            .collect();
        providers.sort_unstable();
        let pinned = |p: u64, m: u32| pins.iter().find(|r| r[0] == p && r[1] == u64::from(m)).map(|r| r[2] != 0);
        let catalog = providers
            .into_iter()
            .flat_map(|(provider, prefab)| data.providers[&prefab].iter().map(move |&m| (provider, m)))
            .map(|(provider, mission)| Candidate { provider, mission, valid: data.validity(mission).or_else(|| pinned(provider, mission)) })
            .collect();
        Self::new(catalog)
    }

    pub(super) fn store(&mut self, c: State) {
        match self.states.iter_mut().find(|s| s.provider == c.provider && s.mission == c.mission) {
            Some(s) => *s = c,
            None => self.states.push(c),
        }
    }
}

fn load(world: &mut World) -> Option<Missions> {
    let pins = world.get_resource::<SpawnPins>().map(|p| p.missions.clone()).unwrap_or_default();
    Missions::from_world(world, &pins).or_else(|| Missions::from_pins(&pins))
}

/// The table, of `first` alone in a world without one.
pub(super) fn ensure(world: &mut World, first: Candidate) {
    if !world.contains_resource::<Missions>()
        && let Some(m) = load(world).or_else(|| Missions::new(vec![first]))
    {
        world.insert_resource(m);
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
#[crate::probe::hit]
pub fn player_requested_update(world: &mut World, player: Entity) {
    // TODO(exact): vanilla reads realtime live; no same-or-earlier record gives it within 0.4 ms (docs/net/replay/SESSIONS.md § Frame grid).
    let (now, time) = (crate::sim::realtime(world), crate::determinism::start::time(world));
    if !world.contains_resource::<Missions>()
        && let Some(m) = load(world)
    {
        world.insert_resource(m);
    }
    let Some(m) = world.get_resource::<Missions>() else {
        return;
    };
    if !m.pending.is_empty() {
        let mut m = world.resource_mut::<Missions>();
        if !m.waiters.contains(&player) {
            m.waiters.push(player);
        }
        return;
    }
    let mut m = world.resource_mut::<Missions>();
    if now - m.last_queue > QUEUE_COOLDOWN {
        m.last_queue = now;
        m.queued_before = std::mem::replace(&mut m.queued_at, time);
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
#[crate::probe::hit]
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

/// port: BaseMission.UpdateMissionValidStateWorkQueue.RunJob — the queue's jobs run on the next frame
/// (its 0.1 ms budget fits vanilla's few missions: they answer one frame after the request; a
/// replay waits for vanilla's recorded finish, [`pinned_completion`]), then [`finish_queue`].
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let Some(m) = world.get_resource::<Missions>() else {
        return;
    };
    if m.pending.is_empty() {
        return;
    }
    let (waiters, starts) = (m.waiters.clone(), (m.queued_before, m.queued_at));
    match pinned_completion(world, &waiters, starts) {
        Finish::At(at) if now < at => return,
        Finish::Unheard => world.resource_mut::<Missions>().waiters.clear(),
        _ => {}
    }
    finish_queue(world);
}

/// port: BaseMission.Server_SendValidMissionStatesIfWorkQueueComplete — stores the queued
/// states (`Server_UpdateMissionValidState`) and sends the table to every waiter still connected and awake.
#[crate::probe::hit]
fn finish_queue(world: &mut World) {
    // no table yet = vanilla's statics as at start: nothing queued, nobody waiting
    let Some(mut m) = world.get_resource_mut::<Missions>() else {
        return;
    };
    // Gotcha: vanilla stamps a state when its job runs (Server_UpdateMissionValidState, the frames
    // right after the start), not at the later send: ids2-dropzero rsfbot1's join found them stale
    // 3.127 s after the start though the send was 2.90 s back.
    let updated = m.last_queue;
    let jobs: Vec<(usize, Candidate)> = std::mem::take(&mut m.pending).into_iter().map(|i| (i, m.catalog[i])).collect();
    let mut positions = m.world.take();
    let states: Vec<State> = jobs
        .into_iter()
        .map(|(i, c)| {
            let frame = Some(crate::determinism::start::frame_count(world));
            let (valid, frame, points) = match c.valid {
                Some(valid) => (valid, None, Vec::new()),
                None => match positions.get_or_insert_with(|| MissionWorld::load(world)).validate(world, i as u64, c.provider, c.mission) {
                    Some(found) => (found.is_some(), frame, found.unwrap_or_default()),
                    // TODO(exact): a mission with a generator or objective not ported counts as valid
                    None => (true, frame, Vec::new()),
                },
            };
            State { provider: c.provider, mission: c.mission, valid, updated, frame, points }
        })
        .collect();
    let mut m = world.resource_mut::<Missions>();
    m.world = positions;
    for s in states {
        m.store(s);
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

/// The pins' clock (now `clock`) at `Time.time` `time`: the pins' clock keeps pace with `Time.time`,
/// not realtime (which runs ahead through vanilla's stalls, `sim::real_time`).
fn pins_clock_at(world: &World, clock: f64, time: f32) -> f64 {
    clock - f64::from(crate::determinism::start::time(world) - time)
}

/// When the running queue finishes.
enum Finish {
    /// No replay: on the next frame.
    Unpinned,
    /// Vanilla's recorded finish, in `Time.time`.
    At(f32),
    /// Vanilla sent its waiters nothing: none was awake at its finish.
    Unheard,
}

/// In a replay: when vanilla's queue finished (its 0.1 ms per frame budget is CPU time) — its first
/// recorded send to a waiter that is no answer at once. Queues start over `QUEUE_COOLDOWN` apart, so
/// it lies between that long after the one before `(before, started)` and that long after this one
/// (gotcha: it can precede ours by the replay's jitter, antihack3-utf8tp-s8). In `Time.time`: the pins'
/// clock keeps its pace, and realtime's recorded steps jitter back by up to 0.12 s (pilot-s1-r2).
/// TODO(exact): a queue that runs longer than the cooldown counts as unheard.
fn pinned_completion(world: &World, waiters: &[Entity], (before, started): (f32, f32)) -> Finish {
    let (Some(clock), Some(pins)) = (crate::populate::pinned::clock(world), world.get_resource::<SpawnPins>()) else {
        return Finish::Unpinned;
    };
    let until = |start: f32| pins_clock_at(world, clock, start) + f64::from(QUEUE_COOLDOWN);
    let (from, to) = (until(before), until(started));
    let now = crate::determinism::start::time(world);
    waiters
        .iter()
        .filter_map(|&p| world.get::<Player>(p))
        .flat_map(|p| {
            let at_once = pins.notify.mission_at_once_of(p.userid);
            pins.notify.mission_sends_of(p.userid).iter().copied().filter(move |t| !at_once.contains(t))
        })
        .filter(|&t| t > from && t <= to)
        .min_by(f64::total_cmp)
        .map_or(Finish::Unheard, |t| Finish::At(now + (t - clock) as f32 - 0.002))
}

/// port: BasePlayer.Server_SendValidMissionStates
#[crate::probe::hit]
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
