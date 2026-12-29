//! `RelationshipManager`'s teams: the `PlayerTeam`s (restored from the save, created and changed
//! by the team commands and `TryCreateTeam`), each player's `currentTeam`, and what members are
//! told (`update`: `CLIENT_ReceiveTeamInfo`, `CLIENT_ClearTeam`, `CLIENT_PendingInvite`). See
//! docs/server/ADMIN.md § Teams.

pub mod console;
pub mod pins;
mod pool;
pub mod save;
pub mod update;

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::clocks::reads;
use crate::entity::player::{Player, flags, life};

/// `relationshipmanager.maxteamsize` (0 = teams disabled).
pub const MAX_TEAM_SIZE: usize = 8;

/// `RelationshipManager.PlayerTeam`.
#[derive(Debug, Clone, Default)]
pub struct Team {
    pub id: u64,
    pub name: Option<String>,
    pub join_key: Option<String>,
    pub leader: u64,
    pub members: Vec<u64>,
    pub invites: Vec<u64>,
    /// `teamStartTime`, realtime (0 for a loaded team, as vanilla's pooled default).
    pub start: f32,
}

#[derive(Resource, Debug, Default)]
pub struct Teams {
    /// `teams`, in insertion order (the dictionary's while nothing is removed).
    teams: Vec<Team>,
    /// `playerToTeam`: member → team id.
    player_to_team: HashMap<u64, u64>,
    /// `RelationshipManagerDB.lastTeamIndex`.
    last_index: u64,
    /// Names of the save's members and of everyone who joined since (`persistance.GetPlayerName` stand-in).
    pub(crate) saved_names: HashMap<u64, String>,
    messages: pool::FreeMessages,
}

impl Teams {
    pub fn find(&self, id: u64) -> Option<&Team> {
        self.teams.iter().find(|t| t.id == id)
    }

    fn find_mut(&mut self, id: u64) -> Option<&mut Team> {
        self.teams.iter_mut().find(|t| t.id == id)
    }

    /// port: RelationshipManager.FindPlayersTeam
    #[crate::probe::hit]
    pub fn players_team(&self, userid: u64) -> Option<u64> {
        self.player_to_team.get(&userid).copied()
    }

    /// port: RelationshipManager.HasPendingInvite
    #[crate::probe::hit]
    pub fn pending_invite(&self, userid: u64) -> Option<u64> {
        self.teams.iter().find(|t| t.invites.contains(&userid)).map(|t| t.id)
    }
}

fn teams(world: &mut World) -> Mut<'_, Teams> {
    world.get_resource_or_insert_with(Teams::default)
}

pub fn find(world: &World, id: u64) -> Option<&Team> {
    world.get_resource::<Teams>()?.find(id)
}

pub fn userid(world: &World, e: Entity) -> u64 {
    world.get::<Player>(e).map_or(0, |p| p.userid)
}

/// `BasePlayer.currentTeam`: set from `playerToTeam` at PlayerInit and kept equal to it by every
/// team change, so ours reads the map.
pub fn current_team(world: &World, e: Entity) -> u64 {
    let id = userid(world, e);
    world.get_resource::<Teams>().and_then(|t| t.players_team(id)).unwrap_or(0)
}

/// `BasePlayer.Save`'s `currentTeam`: the id for disk, the owner and an admin viewer, else
/// `ulong.MaxValue` (-1) when in a team.
pub fn saved_current_team(world: &World, userid: u64, unredacted: bool) -> u64 {
    let id = world.get_resource::<Teams>().and_then(|t| t.players_team(userid)).unwrap_or(0);
    if unredacted || id == 0 { id } else { u64::MAX }
}

/// port: RelationshipManager.FindByID — an active player, else a sleeper.
#[crate::probe::hit]
pub fn find_player(world: &World, userid: u64) -> Option<Entity> {
    crate::admin::find_by_id(world, userid).or_else(|| {
        world
            .try_query::<(Entity, &Player)>()?
            .iter(world)
            .find(|(_, p)| p.userid == userid && p.owner.is_none() && p.has(flags::SLEEPING))
            .map(|(e, _)| e)
    })
}

pub fn is_dead(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_none_or(|p| p.lifestate == life::DEAD)
}

/// port: RelationshipManager.CreateTeam() — the next `lastTeamIndex`.
#[crate::probe::hit]
pub fn create_team(world: &mut World) -> u64 {
    let start = reads::call(world, reads::TEAM_CREATE, 0).read();
    let pinned = world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| p.teams.team_ids.clone());
    let mut t = teams(world);
    // Gotcha: vanilla's counter lives in relationship.289.db, not the save; a replay takes the
    // next id vanilla used (pins `team_ids`) instead of the highest saved one.
    if let Some(&id) = pinned.iter().flatten().find(|&&id| id > t.last_index) {
        t.last_index = id - 1;
    }
    t.last_index += 1;
    let id = t.last_index;
    t.teams.push(Team { id, start, ..Default::default() });
    id
}

/// port: PlayerTeam.AddPlayer(BasePlayer, bool) — not when already in a team.
#[crate::probe::hit]
pub fn add_player(world: &mut World, team: u64, player: Entity) -> bool {
    if current_team(world, player) != 0 {
        return false;
    }
    let id = userid(world, player);
    if !add_player_id(world, team, id, false) {
        return false;
    }
    world.entity_mut(player).insert(crate::entity::NetworkDirty);
    crate::base::bag_teams::update_teams_bags(world, team);
    true
}

/// port: PlayerTeam.AddPlayer(ulong, bool) — no duplicate, at most `MAX_TEAM_SIZE`.
#[crate::probe::hit]
pub fn add_player_id(world: &mut World, team: u64, userid: u64, skip_dirty: bool) -> bool {
    let mut t = teams(world);
    let Some(team_ref) = t.find_mut(team) else {
        return false;
    };
    if team_ref.members.contains(&userid) || team_ref.members.len() >= MAX_TEAM_SIZE {
        return false;
    }
    team_ref.members.push(userid);
    t.player_to_team.insert(userid, team);
    if !skip_dirty {
        mark_dirty(world, team);
    }
    true
}

/// port: PlayerTeam.RemovePlayer — the removed player's team cleared, the leadership passed to
/// the first member left or the team disbanded, then the rest told.
#[crate::probe::hit]
pub fn remove_player(world: &mut World, team: u64, userid: u64) -> bool {
    let mut t = teams(world);
    let Some(team_ref) = t.find_mut(team) else {
        return false;
    };
    let Some(i) = team_ref.members.iter().position(|&m| m == userid) else {
        return false;
    };
    team_ref.members.remove(i);
    let (leader, next) = (team_ref.leader, team_ref.members.first().copied());
    t.player_to_team.remove(&userid);
    if let Some(p) = find_player(world, userid) {
        update::clear_team(world, p);
        crate::base::bag_teams::update_my_bags(world, userid);
        crate::base::bag_teams::update_teams_bags(world, team);
    }
    if leader == userid {
        match next {
            Some(n) => set_leader(world, team, n),
            None => disband(world, team, leader),
        }
    }
    mark_dirty(world, team);
    true
}

/// port: PlayerTeam.SetTeamLeader
#[crate::probe::hit]
pub fn set_leader(world: &mut World, team: u64, leader: u64) {
    if crate::plugins::team_hooks::member_promote(world, team, leader) {
        return;
    }
    if let Some(t) = teams(world).find_mut(team) {
        t.leader = leader;
    }
    mark_dirty(world, team);
}

/// port: RelationshipManager.DisbandTeam
#[crate::probe::hit]
fn disband(world: &mut World, team: u64, leader: u64) {
    use crate::plugins::team_hooks::disband as hook;
    if hook(world, rsf_plugins::Hook::OnTeamDisband, team, leader) {
        return;
    }
    teams(world).teams.retain(|t| t.id != team);
    hook(world, rsf_plugins::Hook::OnTeamDisbanded, team, leader);
}

/// port: PlayerTeam.MarkDirty — every member found gets `UpdateTeam(teamID)`.
#[crate::probe::hit]
pub fn mark_dirty(world: &mut World, team: u64) {
    let members = find(world, team).map(|t| t.members.clone()).unwrap_or_default();
    for m in members {
        if let Some(p) = find_player(world, m) {
            update::update_team(world, p, team);
        }
    }
}

/// port: PlayerTeam.SendInvite(BasePlayer, ulong) — at most 9 invites kept (oldest dropped),
/// sent only while the leader is found.
#[crate::probe::hit]
pub fn send_invite(world: &mut World, team: u64, to: Option<Entity>, id: u64) {
    let Some(leader) = find(world, team).map(|t| t.leader) else {
        return;
    };
    if let Some(t) = teams(world).find_mut(team)
        && t.invites.len() > 8
    {
        t.invites.remove(0);
    }
    let Some(lp) = find_player(world, leader) else {
        return;
    };
    if let Some(t) = teams(world).find_mut(team)
        && !t.invites.contains(&id)
    {
        t.invites.push(id);
    }
    if let Some(p) = to {
        let name = crate::admin::display_name(world, lp);
        update::pending_invite(world, p, &name, leader, team);
    }
}

/// Removes `userid`'s invite to `team`.
pub fn drop_invite(world: &mut World, team: u64, userid: u64) -> bool {
    let mut all = teams(world);
    let Some(t) = all.find_mut(team) else {
        return false;
    };
    let had = t.invites.contains(&userid);
    t.invites.retain(|&i| i != userid);
    had
}

/// port: RelationshipManager.Load (teams) — each saved team, then every member's `playerToTeam`.
#[crate::probe::hit]
pub fn load(world: &mut World, saved: &rsf_proto::generated::protobuf::RelationshipManager) {
    let mut t = teams(world);
    t.messages.cycle(saved.team_list.len());
    for s in &saved.team_list {
        let team = Team {
            id: s.team_id,
            name: s.team_name.clone(),
            join_key: s.join_key.clone(),
            leader: s.team_leader,
            members: s.members.iter().map(|m| m.user_id).collect(),
            invites: s.invites.clone(),
            start: 0.0,
        };
        for m in &s.members {
            if let Some(n) = &m.display_name {
                t.saved_names.insert(m.user_id, n.clone());
            }
            t.player_to_team.insert(m.user_id, s.team_id);
        }
        t.last_index = t.last_index.max(s.team_id);
        match t.teams.iter_mut().find(|x| x.id == s.team_id) {
            Some(x) => *x = team,
            None => t.teams.push(team),
        }
    }
}
