//! What a player hears about its team: `BasePlayer.TeamUpdate` (`CLIENT_ReceiveTeamInfo`, also
//! its `InvokeRandomized(TeamUpdate, 1, 4, 1)` while awake and the `DelayedTeamUpdate` 1 s after
//! EnterGame), `ClearTeam` and the pending invite.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{PlayerTeam, PlayerTeamTeamMember};
use rsf_proto::generated::unityengine::Vector3;

use super::{MAX_TEAM_SIZE, current_team, find, find_player, teams, userid};
use crate::clocks::reads;
use crate::deployable::ctx::Args;
use crate::entity::player::{Player, flags};
use crate::entity::{NetworkDirty, Networkable};
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::StringPool;

/// `InvokeRandomized(TeamUpdate, 1f, 4f, 1f)`.
const PERIOD: f32 = 4.0;
const PERIOD_RANDOM: f32 = 1.0;
const FIRST: f32 = 1.0;

/// The player's pending team invokes, sim seconds, and the frame each was registered on.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct TeamInvokes {
    delayed: Option<f32>,
    periodic: Option<f32>,
    delayed_reg: u64,
    periodic_reg: u64,
}

/// `entity.ClientRPC(RpcTarget.Player(name, player), args)` on the player itself.
fn own_rpc(world: &mut World, player: Entity, name: &str, args: Vec<u8>) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) else {
        return;
    };
    let name_id = world.resource::<StringPool>().get(name);
    crate::entity::rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name_id, args);
}

fn edit_invokes(world: &mut World, player: Entity, edit: impl FnOnce(&mut TeamInvokes)) {
    match world.get_mut::<TeamInvokes>(player) {
        Some(mut inv) => edit(&mut inv),
        None => {
            let mut inv = TeamInvokes::default();
            edit(&mut inv);
            world.entity_mut(player).insert(inv);
        }
    }
}

/// port: BasePlayer.ClearTeam
#[crate::probe::hit]
pub fn clear_team(world: &mut World, player: Entity) {
    own_rpc(world, player, "CLIENT_ClearTeam", Vec::new());
    world.entity_mut(player).insert(NetworkDirty);
}

/// `CLIENT_PendingInvite(leaderName, leaderID, teamID)`; all empty = `ClearPendingInvite`.
pub fn pending_invite(world: &mut World, player: Entity, leader_name: &str, leader: u64, team: u64) {
    let args = Args::new().string(leader_name).u64(leader).u64(team).0;
    own_rpc(world, player, "CLIENT_PendingInvite", args);
}

/// port: BasePlayer.UpdateTeam — `ClearTeam` when the team is gone, else `TeamUpdate`.
#[crate::probe::hit]
pub fn update_team(world: &mut World, player: Entity, team: u64) {
    world.entity_mut(player).insert(NetworkDirty);
    if find(world, team).is_none() {
        clear_team(world, player);
    } else {
        team_update(world, player, false);
    }
}

fn connected(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_some_and(|p| p.owner.is_some())
}

/// port: BasePlayer.TeamUpdate(bool) — the team as this player sees it; a full update first
/// refreshes every other member found, then the leader. No tutorials or achievements.
#[crate::probe::hit]
pub fn team_update(world: &mut World, player: Entity, full: bool) {
    let team_id = current_team(world, player);
    if MAX_TEAM_SIZE == 0 || !connected(world, player) || team_id == 0 {
        return;
    }
    let Some(team) = find(world, team_id).cloned() else {
        return;
    };
    let user = userid(world, player);
    let now = reads::call(world, reads::TEAM_SEND, user).read();
    let start = start_time(world, &team, now);
    let mut msg = PlayerTeam {
        team_id,
        team_leader: team.leader,
        team_name: team.name.clone(),
        team_lifetime: now - start,
        join_key: teams(world).messages.take(),
        ..Default::default()
    };
    for &m in &team.members {
        let found = find_player(world, m);
        msg.members.push(member(world, m, found));
        if found.is_some_and(|p| p != player) {
            msg.team_pings.extend_from_slice(crate::combat::pings::pings(world, m));
        }
        if let Some(p) = found.filter(|&p| full && p != player) {
            team_update(world, p, false);
        }
    }
    if crate::persist::player_states::cached(world, team.leader).is_none() {
        crate::persist::player_states::load(world, team.leader);
    }
    msg.leader_map_notes = crate::combat::map_markers::points_of_interest(world, team.leader).to_vec();
    match msg.to_bytes() {
        Ok(args) => own_rpc(world, player, "CLIENT_ReceiveTeamInfo", args),
        Err(e) => tracing::error!("encoding PlayerTeam: {e}"),
    }
    if let Some(l) = find_player(world, team.leader).filter(|&l| full && l != player) {
        team_update(world, l, false);
    }
    teams(world).messages.give_back();
}

fn member(world: &World, userid: u64, found: Option<Entity>) -> PlayerTeamTeamMember {
    let Some(e) = found else {
        return PlayerTeamTeamMember {
            display_name: Some(super::save::member_name(world, userid)),
            user_id: userid,
            ..Default::default()
        };
    };
    let p = world.get::<Player>(e);
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    PlayerTeamTeamMember {
        display_name: p.map(|p| p.name.clone()),
        user_id: userid,
        health_fraction: if crate::combat::health_port::is_alive(world, e) { crate::combat::health_port::health_fraction(world, e) } else { 0.0 },
        position: Vector3 { x: pos.x, y: pos.y, z: pos.z },
        online: p.is_some() && !crate::entity::player_flags::is_sleeping(world, e),
        wounded: crate::combat::wounded::is_wounded(world, e),
        team_id: 0,
    }
}

/// port: BasePlayer.PlayerInit's `SetPlayerName` and pending invite — a player in no team with an invite
/// whose leader is found hears it again.
#[crate::probe::hit]
pub fn on_player_init(world: &mut World, player: Entity) {
    let id = userid(world, player);
    let name = crate::admin::display_name(world, player);
    if let Some(mut t) = world.get_resource_mut::<super::Teams>() {
        t.saved_names.insert(id, name);
    }
    if current_team(world, player) != 0 {
        return;
    }
    let Some(team) = world.get_resource::<super::Teams>().and_then(|t| t.pending_invite(id)) else {
        return;
    };
    let Some(leader) = find(world, team).map(|t| t.leader) else {
        return;
    };
    let Some(lp) = find_player(world, leader) else {
        return;
    };
    let name = crate::admin::display_name(world, lp);
    pending_invite(world, player, &name, leader, team);
}

pub const DELAYED_TEAM_UPDATE: &str = "BasePlayer.DelayedTeamUpdate";

/// port: BasePlayer.EnterGame's `Invoke(DelayedTeamUpdate, 1f)`.
#[crate::probe::hit]
pub fn on_enter_game(world: &mut World, player: Entity) {
    if world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        return crate::entity::invoke_handler::invoke_randomized(world, player, DELAYED_TEAM_UPDATE, FIRST, -1.0, 0.0);
    }
    if crate::populate::rejoin::rejoining(world) {
        return;
    }
    let (at, reg) = (world.resource::<SimTime>().seconds() + FIRST, world.resource::<SimTime>().frame);
    edit_invokes(world, player, |i| (i.delayed, i.delayed_reg) = (Some(at), reg));
}

/// port: BasePlayer.EndSleeping's `InvokeRandomized(TeamUpdate, 1f, 4f, 1f)` (StartSleeping
/// cancels it: [`frame`] drops it from a sleeper). Under lockstep the vanilla InvokeHandler runs
/// it instead (`entity::player::end_sleeping_invokes`).
#[crate::probe::hit]
pub fn on_end_sleeping(world: &mut World, player: Entity) {
    let lockstep = world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>();
    if MAX_TEAM_SIZE > 0 && !lockstep {
        let (at, reg) = (world.resource::<SimTime>().seconds() + FIRST, world.resource::<SimTime>().frame);
        edit_invokes(world, player, |i| (i.periodic, i.periodic_reg) = (Some(at), reg));
    }
}

/// Runs the due team invokes in vanilla's InvokeHandler list order — registration order, then net
/// id — never query order. TODO(exact): another invoke's swap-remove moves one in vanilla's list.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let all: Vec<(Entity, TeamInvokes, u64)> = crate::entity::net_cached::with_query::<(Entity, &TeamInvokes), (), _>(world, |q, world| {
        q.iter(world).map(|(e, t)| (e, *t, world.get::<Networkable>(e).map_or(u64::MAX, |n| n.id.0))).collect()
    });
    let mut due: Vec<((u64, u64), Entity, bool)> = Vec::new();
    for (e, t, id) in all {
        if t.delayed.is_some_and(|at| now >= at) {
            due.push(((t.delayed_reg, id), e, false));
        }
        if t.periodic.is_some_and(|at| now >= at) {
            due.push(((t.periodic_reg, id), e, true));
        }
    }
    due.sort_by_key(|d| d.0);
    for (_, e, periodic) in due {
        if !periodic {
            edit_invokes(world, e, |i| i.delayed = None);
            let team = current_team(world, e);
            update_team(world, e, team);
            continue;
        }
        let Some(at) = world.get::<TeamInvokes>(e).and_then(|t| t.periodic).filter(|&at| now >= at) else {
            continue;
        };
        if world.get::<Player>(e).is_none_or(|p| p.has(flags::SLEEPING)) {
            edit_invokes(world, e, |i| i.periodic = None);
            continue;
        }
        let next = next_periodic(world, e, at, now);
        edit_invokes(world, e, |i| i.periodic = next);
        team_update(world, e, false);
    }
}

/// `InvokeHandlerBase.DoTick`'s next run of a randomized repeat — or, in a replay, vanilla's
/// recorded run within the random's reach (pins `team_updates_by_user`), `None` when it was cancelled first.
fn next_periodic(world: &mut World, e: Entity, at: f32, now: f32) -> Option<f32> {
    let late = (now - at) % PERIOD;
    let nominal = now + PERIOD - late;
    match pinned_run(world, e, nominal) {
        Some(None) if runs_recorded(world) => None,
        Some(pinned) => Some(pinned.unwrap_or(nominal)),
        None => Some(nominal + crate::rand::range(world, "BasePlayer.TeamUpdate.invoke", -PERIOD_RANDOM, PERIOD_RANDOM)),
    }
}

fn runs_recorded(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.teams.team_runs_recorded)
}

/// `teamStartTime`. A team loaded from a replay's save (start 0: vanilla's isn't saved) has the one
/// recorded at the start mark (`reads::team_start`); without that record it is anchored once on
/// vanilla's first `teamLifetime` in the window (`TeamPins::first_lifetime`), shifted by how far
/// this send is from that one.
fn start_time(world: &mut World, team: &super::Team, now: f32) -> f32 {
    if team.start != 0.0 {
        return team.start;
    }
    if let Some(start) = reads::team_start(world, team.id) {
        return start;
    }
    let Some(clock) = crate::populate::pinned::clock(world) else { return 0.0 };
    let Some([at, lifetime]) = world.get_resource::<crate::gather::pins::SpawnPins>().and_then(|p| p.teams.first_lifetime(team.id)) else {
        return 0.0;
    };
    let start = anchored_start(now, clock, at, lifetime);
    if let Some(t) = super::teams(world).find_mut(team.id) {
        t.start = start;
    }
    start
}

/// The `teamStartTime` that makes a send at `now` (pins' `clock`) report vanilla's `lifetime`
/// recorded at pins' `at`, plus the time between the two.
pub fn anchored_start(now: f32, clock: f64, at: f64, lifetime: f64) -> f32 {
    now - (lifetime + (clock - (at - f64::from(SEND_LAG)))) as f32
}

/// In a replay (`None` otherwise): the recorded `CLIENT_ReceiveTeamInfo` nearest `nominal`
/// within ±`PERIOD_RANDOM`, on the sim clock.
fn pinned_run(world: &World, e: Entity, nominal: f32) -> Option<Option<f32>> {
    let clock = crate::populate::pinned::clock(world)?;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let offset = f64::from(world.resource::<SimTime>().seconds()) - clock;
    let target = f64::from(nominal) - offset;
    let run = pins
        .teams
        .updates_of(userid(world, e))
        .iter()
        .filter(|&&t| (t - target).abs() <= f64::from(PERIOD_RANDOM))
        .min_by(|a, b| (*a - target).abs().total_cmp(&(*b - target).abs()))
        .map(|&t| (t + offset) as f32 - SEND_LAG);
    Some(run)
}

/// A recorded send trails its frame's start by about this much (`entity::inventory`'s).
const SEND_LAG: f32 = 0.002;
