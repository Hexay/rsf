//! The disk form of the teams.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{PlayerTeam, PlayerTeamTeamMember};

use super::{Team, Teams, find_player};

/// port: RelationshipManager.Save (forDisk, `teamList`) — every team in the dictionary's order.
/// TODO(exact): a team made after another was disbanded takes the freed dictionary slot; ours goes last.
#[crate::probe::hit]
pub fn team_list(world: &World) -> Vec<PlayerTeam> {
    let Some(teams) = world.get_resource::<Teams>() else { return Vec::new() };
    let team = |t: &Team| PlayerTeam {
        team_leader: t.leader,
        team_id: t.id,
        team_name: t.name.clone(),
        join_key: t.join_key.clone(),
        invites: t.invites.clone(),
        members: t.members.iter().map(|&m| PlayerTeamTeamMember { display_name: Some(member_name(world, m)), user_id: m, ..Default::default() }).collect(),
        ..Default::default()
    };
    teams.messages.cycle(teams.teams.len());
    teams.teams.iter().map(team).collect()
}

/// A found player's `displayName`, else `persistance.GetPlayerName`, else "DEAD".
pub(super) fn member_name(world: &World, userid: u64) -> String {
    if let Some(p) = find_player(world, userid) {
        return crate::admin::display_name(world, p);
    }
    let saved = world.get_resource::<Teams>().and_then(|t| t.saved_names.get(&userid).cloned());
    saved.unwrap_or_else(|| "DEAD".to_owned())
}
