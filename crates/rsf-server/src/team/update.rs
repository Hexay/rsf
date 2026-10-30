//! Team info to a member's client (`BasePlayer.TeamUpdate` → `CLIENT_ReceiveTeamInfo`), its
//! invokes — EnterGame's `DelayedTeamUpdate` (1 s) and EndSleeping's
//! `InvokeRandomized(TeamUpdate, 1, 4, 1)`, cancelled by StartSleeping — and `ClearTeam`. A replay
//! follows vanilla's recorded runs (`team::pins`).

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{PlayerTeam, PlayerTeamTeamMember};
use rsf_proto::generated::unityengine::Vector3;

use super::{Teams, current_team, player_entity, teams_enabled};
use crate::entity::player::{Player, flags, life};
use crate::entity::{NetworkDirty, Networkable, Transform};
use crate::notify::rpc_to_player;
use crate::rand::UnityRandom;
use crate::sim::SimTime;

/// `InvokeRandomized(TeamUpdate, 1f, 4f, 1f)`.
const FIRST: f32 = 1.0;
const PERIOD: f32 = 4.0;
const JITTER: f32 = 1.0;
/// `Invoke(DelayedTeamUpdate, 1f)`.
const DELAYED: f32 = 1.0;

/// A player's team invokes (sim seconds).
#[derive(Component, Debug, Clone)]
pub struct TeamClock {
    /// `TeamUpdate`'s next run; `None` while not invoking.
    next: Option<f32>,
    /// The pending `DelayedTeamUpdate`.
    delayed: Option<f32>,
    /// Woken in a replayed window before the pins' clock started: the invoke's phase is
    /// vanilla's, set once the clock runs (`pins::first_run`).
    await_clock: bool,
    /// The invoke's `Random.Range` jitter. Gotcha: vanilla draws it from the global stream; a
    /// per-player generator keeps it from shifting every other unpinned draw.
    jitter: UnityRandom,
}

fn clock(world: &mut World, e: Entity) -> Mut<'_, TeamClock> {
    if world.get::<TeamClock>(e).is_none() {
        let seed = world.get::<Networkable>(e).map_or(0, |n| n.id.0 as i32);
        let c = TeamClock { next: None, delayed: None, await_clock: false, jitter: UnityRandom::init_state(seed) };
        world.entity_mut(e).insert(c);
    }
    world.get_mut::<TeamClock>(e).expect("inserted above")
}

/// port: BasePlayer.EnterGame's `Invoke(DelayedTeamUpdate, 1f)` — not for a replayed window's
/// rejoin (vanilla's player never left).
pub fn on_enter_game(world: &mut World, e: Entity) {
    if super::pins::is_window_rejoin(world) {
        return;
    }
    let now = world.resource::<SimTime>().seconds();
    clock(world, e).delayed = Some(now + DELAYED);
}

/// port: BasePlayer.EndSleeping's `InvokeRandomized(TeamUpdate, 1f, 4f, 1f)` (teams enabled).
pub fn on_end_sleeping(world: &mut World, e: Entity) {
    if !teams_enabled(world) {
        return;
    }
    let now = world.resource::<SimTime>().seconds();
    let rejoin = super::pins::is_window_rejoin(world);
    let mut c = clock(world, e);
    c.next = (!rejoin).then_some(now + FIRST);
    c.await_clock = rejoin;
}

/// Each frame (Inbound): due invokes per player in net id order.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut q = world.query::<(Entity, &Networkable, &TeamClock)>();
    let mut due: Vec<(u64, Entity)> = q.iter(world).map(|(e, n, _)| (n.id.0, e)).collect();
    due.sort_unstable();
    for (_, e) in due {
        let asleep = world.get::<Player>(e).is_none_or(|p| p.has(flags::SLEEPING));
        if asleep {
            let mut c = clock(world, e);
            c.next = None;
            c.await_clock = false;
        }
        if world.get::<TeamClock>(e).is_some_and(|c| c.await_clock) {
            if let Some(t) = super::pins::first_run(world, e) {
                let mut c = clock(world, e);
                c.next = Some(t);
                c.await_clock = false;
            }
        }
        if world.get::<TeamClock>(e).and_then(|c| c.delayed).is_some_and(|t| t <= now) {
            clock(world, e).delayed = None;
            let userid = world.get::<Player>(e).map_or(0, |p| p.userid);
            let team = current_team(world, userid);
            update_team(world, e, team);
        }
        let Some(t) = world.get::<TeamClock>(e).and_then(|c| c.next).filter(|&t| t <= now) else {
            continue;
        };
        // InvokeHandlerBase.DoTick: the next run keeps the period's phase, plus the jitter.
        let next = match super::pins::next_run(world, e, t) {
            Some(p) => p,
            None => {
                let mut c = clock(world, e);
                let jitter = c.jitter.range(-JITTER, JITTER);
                now + PERIOD - (now - t) % PERIOD + jitter
            }
        };
        clock(world, e).next = Some(next);
        team_update(world, e, false);
    }
}

/// port: BasePlayer.UpdateTeam — the new team (`currentTeam` is the team list's) networked, then
/// its info, or `ClearTeam` when there is no such team.
pub fn update_team(world: &mut World, e: Entity, team: u64) {
    world.entity_mut(e).insert(NetworkDirty);
    let exists = world.get_resource::<Teams>().is_some_and(|t| t.teams.contains_key(&team));
    if exists {
        team_update(world, e, false);
    } else {
        clear_team(world, e);
    }
}

/// port: BasePlayer.ClearTeam
pub fn clear_team(world: &mut World, e: Entity) {
    rpc_to_player(world, e, e, "CLIENT_ClearTeam", Vec::new());
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: BasePlayer.ClearPendingInvite
pub fn clear_pending_invite(world: &mut World, e: Entity) {
    send_pending_invite(world, e, "", 0, 0);
}

/// `CLIENT_PendingInvite(leaderName, leaderId, teamId)`.
pub fn send_pending_invite(world: &mut World, e: Entity, leader_name: &str, leader: u64, team: u64) {
    let mut args = (leader_name.len() as u32).to_le_bytes().to_vec();
    args.extend_from_slice(leader_name.as_bytes());
    args.extend_from_slice(&leader.to_le_bytes());
    args.extend_from_slice(&team.to_le_bytes());
    rpc_to_player(world, e, e, "CLIENT_PendingInvite", args);
}

/// port: BasePlayer.TeamUpdate(fullTeamUpdate) — teams enabled, connected, in a team: each
/// member's name, health, position and state, the other members' pings and the leader's map
/// notes; a full update has every other member (and the leader once more) send theirs too.
pub fn team_update(world: &mut World, e: Entity, full: bool) {
    let Some((userid, connected)) = world.get::<Player>(e).map(|p| (p.userid, p.owner.is_some())) else {
        return;
    };
    let team_id = current_team(world, userid);
    if !teams_enabled(world) || !connected || team_id == 0 {
        return;
    }
    let Some(team) = world.get_resource::<Teams>().and_then(|t| t.teams.get(&team_id)).cloned() else {
        return;
    };
    let now = world.resource::<SimTime>().seconds();
    let mut msg = PlayerTeam {
        team_id,
        team_leader: team.leader,
        team_name: Some(team.name.clone()),
        team_lifetime: now - team.start_time,
        ..Default::default()
    };
    let mut others = Vec::new();
    for &m in &team.members {
        let pe = player_entity(world, m);
        msg.members.push(member(world, m, pe));
        if let Some(pe) = pe.filter(|&pe| pe != e) {
            msg.team_pings.extend(super::markers::pings_of(world, m));
            others.push(pe);
        }
    }
    msg.leader_map_notes = super::markers::points_of(world, team.leader);
    match msg.to_bytes() {
        Ok(args) => rpc_to_player(world, e, e, "CLIENT_ReceiveTeamInfo", args),
        Err(err) => tracing::error!("encoding PlayerTeam: {err}"),
    }
    if full {
        for pe in others {
            team_update(world, pe, false);
        }
        if let Some(le) = player_entity(world, team.leader).filter(|&le| le != e) {
            team_update(world, le, false);
        }
    }
}

/// port: TeamUpdate's `TeamMember` — "DEAD" for a member with no player and no saved name.
fn member(world: &World, userid: u64, e: Option<Entity>) -> PlayerTeamTeamMember {
    let p = e.and_then(|e| world.get::<Player>(e));
    let name = p.map(|p| p.name.clone()).or_else(|| {
        world.get_resource::<Teams>().and_then(|t| t.saved_name(userid)).map(str::to_owned)
    });
    let pos = e.and_then(|e| world.get::<Transform>(e)).map_or(Vector3::default(), |t| t.position.proto());
    PlayerTeamTeamMember {
        display_name: Some(name.unwrap_or_else(|| "DEAD".to_owned())),
        user_id: userid,
        health_fraction: p.filter(|p| p.lifestate == life::ALIVE).map_or(0.0, |p| p.health / 100.0),
        position: pos,
        online: p.is_some_and(|p| !p.has(flags::SLEEPING)),
        wounded: p.is_some_and(|p| p.has(crate::combat::wounded::WOUNDED)),
        team_id: 0,
    }
}
