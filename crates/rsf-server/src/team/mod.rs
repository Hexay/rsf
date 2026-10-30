//! `RelationshipManager`'s teams (`PlayerTeam`): create, invite, join, leave, kick, promote, the
//! team ids in the `.sav`, and the RelationshipManager entity's own save. Team info snapshots and
//! their invokes are `update`, the `relationshipmanager.*` commands `console`, map notes and pings
//! `markers`. Contacts (acquaintances) are `notify::contacts`. See docs/server/TEAMS.md.

pub mod console;
pub mod markers;
pub mod pins;
pub mod update;

use std::collections::{BTreeMap, HashMap};

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::generated::protobuf::{
    Entity as ProtoEntity, PlayerTeam, PlayerTeamTeamMember, RelationshipManager,
};

use crate::entity::player::Player;
use crate::entity::rpc_server::{RpcError, calls_per_second};
use crate::entity::save::SaveInfo;
use crate::entity::{NetworkDirty, Networkable};
use crate::sim::SimTime;

/// `RelationshipManager.TryCreateTeam` (RPC id).
const TRY_CREATE_TEAM: u32 = 2_865_758_366;

/// A `RelationshipManager.PlayerTeam`.
#[derive(Debug, Clone, Default)]
pub struct Team {
    pub id: u64,
    pub name: String,
    pub leader: u64,
    pub members: Vec<u64>,
    pub invites: Vec<u64>,
    pub join_key: Option<String>,
    /// `teamStartTime`, sim seconds (a loaded team's is 0).
    pub start_time: f32,
}

#[derive(Resource, Debug, Default)]
pub struct Teams {
    /// `teams`, by id (vanilla's dictionary keeps insertion order; ids only grow).
    pub teams: BTreeMap<u64, Team>,
    /// `playerToTeam`.
    by_player: HashMap<u64, u64>,
    /// `RelationshipManagerDB.lastTeamIndex` (vanilla keeps it in `relationship.289.db`): the
    /// highest saved team id until a replay pins vanilla's (`team::pins`).
    pub last_index: u64,
    /// Saved display names (`TeamMember.displayName`) of members with no player entity.
    names: HashMap<u64, String>,
}

impl Teams {
    /// port: RelationshipManager.FindPlayersTeam
    pub fn of_player(&self, userid: u64) -> Option<&Team> {
        self.teams.get(self.by_player.get(&userid)?)
    }

    /// The saved name of a member without a player (`persistance.GetPlayerName`).
    pub fn saved_name(&self, userid: u64) -> Option<&str> {
        self.names.get(&userid).map(String::as_str)
    }
}

fn teams(world: &mut World) -> Mut<'_, Teams> {
    if !world.contains_resource::<Teams>() {
        world.init_resource::<Teams>();
    }
    world.resource_mut::<Teams>()
}

/// `BasePlayer.currentTeam`: the player's team id, 0 for none.
pub fn current_team(world: &World, userid: u64) -> u64 {
    world.get_resource::<Teams>().and_then(|t| t.by_player.get(&userid).copied()).unwrap_or(0)
}

/// port: RelationshipManager.maxTeamSize (no game mode overrides it).
pub fn max_team_size(world: &World) -> i32 {
    world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("relationshipmanager.maxteamsize")?.parse().ok())
        .unwrap_or(8)
}

/// port: RelationshipManager.TeamsEnabled
pub fn teams_enabled(world: &World) -> bool {
    max_team_size(world) > 0
}

/// port: RelationshipManager.FindByID — the awake player with that id, else the sleeper.
pub fn player_entity(world: &mut World, userid: u64) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Player, &Networkable)>();
    let mut found: Vec<(bool, u64, Entity)> = q
        .iter(world)
        .filter(|(_, p, _)| p.userid == userid)
        .map(|(e, p, n)| (p.owner.is_none(), n.id.0, e))
        .collect();
    found.sort_unstable();
    found.first().map(|f| f.2)
}

/// port: PlayerTeam.GetOnlineMemberConnections for `userid`'s team; `None` without a team.
pub fn online_member_connections(world: &mut World, userid: u64) -> Option<Vec<crate::net::ConnId>> {
    let members = world.get_resource::<Teams>()?.of_player(userid)?.members.clone();
    let players: Vec<Entity> = members.into_iter().filter_map(|m| player_entity(world, m)).collect();
    Some(players.into_iter().filter_map(|e| world.get::<Player>(e).and_then(|p| p.owner)).collect())
}

/// port: RelationshipManager.CreateTeam — the next id from the team index.
pub fn create_team(world: &mut World) -> u64 {
    let now = world.resource::<SimTime>().seconds();
    let mut t = teams(world);
    t.last_index += 1;
    let id = t.last_index;
    t.teams.insert(id, Team { id, start_time: now, ..Default::default() });
    id
}

/// port: RelationshipManager.CreateTeam(customId) (`createAndAddToTeam`).
pub fn create_team_with_id(world: &mut World, id: u64) {
    let now = world.resource::<SimTime>().seconds();
    teams(world).teams.insert(id, Team { id, start_time: now, ..Default::default() });
}

/// port: PlayerTeam.AddPlayer(BasePlayer) — a player already in a team is refused; then the id
/// overload (no duplicate, room under `maxTeamSize`, `MarkDirty`) and the network update.
pub fn add_player(world: &mut World, team: u64, player: Entity) -> bool {
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else {
        return false;
    };
    if current_team(world, userid) != 0 || !add_player_id(world, team, userid) {
        return false;
    }
    world.entity_mut(player).insert(NetworkDirty);
    true
}

/// port: PlayerTeam.AddPlayer(ulong)
pub fn add_player_id(world: &mut World, team: u64, userid: u64) -> bool {
    let max = max_team_size(world);
    {
        let mut t = teams(world);
        let Some(tm) = t.teams.get_mut(&team) else {
            return false;
        };
        if tm.members.contains(&userid) || tm.members.len() as i32 >= max {
            return false;
        }
        tm.members.push(userid);
        t.by_player.insert(userid, team);
    }
    mark_dirty(world, team);
    true
}

/// port: PlayerTeam.RemovePlayer — the leaving player's team is cleared; a leaving leader hands
/// over to the first member left, or the empty team disbands; then `MarkDirty`.
pub fn remove_player(world: &mut World, team: u64, userid: u64) -> bool {
    let (leader, first) = {
        let mut t = teams(world);
        let Some(tm) = t.teams.get_mut(&team).filter(|tm| tm.members.contains(&userid)) else {
            return false;
        };
        tm.members.retain(|&m| m != userid);
        let lf = (tm.leader, tm.members.first().copied());
        t.by_player.remove(&userid);
        lf
    };
    if let Some(e) = player_entity(world, userid) {
        update::clear_team(world, e);
        world.entity_mut(e).insert(NetworkDirty);
    }
    if leader == userid {
        match first {
            Some(m) => set_leader(world, team, m),
            None => {
                teams(world).teams.remove(&team);
            }
        }
    }
    mark_dirty(world, team);
    true
}

/// port: PlayerTeam.SetTeamLeader
pub fn set_leader(world: &mut World, team: u64, userid: u64) {
    if let Some(tm) = teams(world).teams.get_mut(&team) {
        tm.leader = userid;
    }
    mark_dirty(world, team);
}

/// port: PlayerTeam.MarkDirty — every member with a player gets `UpdateTeam`.
pub fn mark_dirty(world: &mut World, team: u64) {
    let members = world.get_resource::<Teams>().and_then(|t| t.teams.get(&team)).map(|t| t.members.clone());
    for m in members.unwrap_or_default() {
        if let Some(e) = player_entity(world, m) {
            update::update_team(world, e, team);
        }
    }
}

/// port: RelationshipManager.TryCreateTeam(BasePlayer) — a player in no team leads a new one.
pub fn try_create_team(world: &mut World, player: Entity) {
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else {
        return;
    };
    if current_team(world, userid) != 0 {
        return;
    }
    let id = create_team(world);
    if let Some(tm) = teams(world).teams.get_mut(&id) {
        tm.leader = userid;
    }
    add_player(world, id, player);
}

/// RPCs on the RelationshipManager entity this module owns; `false` when not one of them.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let is_manager = world
        .get::<Networkable>(target)
        .is_some_and(|n| n.prefab_id == crate::notify::contacts::RELATIONSHIP_MANAGER_PREFAB);
    if !is_manager || msg.name_id != TRY_CREATE_TEAM {
        return Ok(false);
    }
    if calls_per_second(world, player, msg.name_id, 1) && max_team_size(world) != 0 {
        try_create_team(world, player);
    }
    Ok(true)
}

/// port: RelationshipManager.Load(fromDisk)'s teams — each saved team and its members.
pub fn load(world: &mut World, saved: &RelationshipManager) {
    let mut t = teams(world);
    for st in &saved.team_list {
        let members = st.members.iter().map(|m| m.user_id).collect::<Vec<_>>();
        for m in &st.members {
            t.by_player.insert(m.user_id, st.team_id);
            if let Some(n) = &m.display_name {
                t.names.insert(m.user_id, n.clone());
            }
        }
        t.last_index = t.last_index.max(st.team_id);
        t.teams.insert(
            st.team_id,
            Team {
                id: st.team_id,
                name: st.team_name.clone().unwrap_or_default(),
                leader: st.team_leader,
                members,
                invites: st.invites.clone(),
                join_key: st.join_key.clone(),
                start_time: 0.0,
            },
        );
    }
}

/// port: RelationshipManager.Save — `maxTeamSize` always; teams and contacts for disk.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let is_manager = world
        .get::<Networkable>(e)
        .is_some_and(|n| n.prefab_id == crate::notify::contacts::RELATIONSHIP_MANAGER_PREFAB);
    if !is_manager {
        return;
    }
    let mut rm = RelationshipManager { max_team_size: max_team_size(world), ..Default::default() };
    if info.for_disk {
        let t = world.get_resource::<Teams>();
        rm.team_list = t.map(|t| t.teams.values().map(|tm| team_save(world, t, tm)).collect()).unwrap_or_default();
        rm.relationships = crate::notify::contacts::save_relationships(world);
    }
    msg.relationship_manager = Some(Box::new(rm));
}

/// port: BasePlayer.Save's `currentTeam` (others than the owner or an admin viewer see only
/// whether there is one: `ulong.MaxValue`) and `clanId` (network only).
pub fn save_player(world: &World, p: &Player, info: SaveInfo, viewer_admin: bool, msg: &mut ProtoEntity) {
    let Some(bp) = msg.base_player.as_mut() else { return };
    let team = current_team(world, p.userid);
    let owner = p.owner == Some(info.for_connection);
    bp.current_team = if info.for_disk || owner || viewer_admin || team == 0 { team } else { u64::MAX };
    if !info.for_disk {
        bp.clan_id = crate::clan::clan_id_of(world, p.userid);
    }
}

fn team_save(world: &World, t: &Teams, tm: &Team) -> PlayerTeam {
    let name_of = |u: u64| {
        let mut q = world.try_query::<&Player>()?;
        let live = q.iter(world).find(|p| p.userid == u).map(|p| p.name.clone());
        live.or_else(|| t.saved_name(u).map(str::to_owned))
    };
    PlayerTeam {
        team_id: tm.id,
        team_name: Some(tm.name.clone()),
        team_leader: tm.leader,
        join_key: tm.join_key.clone(),
        invites: tm.invites.clone(),
        members: tm
            .members
            .iter()
            .map(|&u| PlayerTeamTeamMember {
                user_id: u,
                display_name: Some(name_of(u).unwrap_or_else(|| "DEAD".to_owned())),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
