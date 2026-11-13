//! Oxide's team and tool-cupboard hooks (docs/server/PLUGINS.md § Entity hooks). A team hook's
//! `PlayerTeam` is rebuilt managed-side from its id (`value2`, the `team` read). `true` = a plugin
//! returned non-null (the vanilla method then returns).

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::call;

fn team_call(world: &mut World, hook: Hook, player: Entity, team: u64, value: u64, ints: [i32; 3]) -> bool {
    subscribed(hook) && call(world, hook, player, None, Args { value, value2: team, ints, ..Args::default() })
}

/// OnTeamCreate(player) — RelationshipManager.TryCreateTeam, a teamless player.
pub fn create(world: &mut World, player: Entity) -> bool {
    subscribed(Hook::OnTeamCreate) && call(world, Hook::OnTeamCreate, player, None, Args::default())
}

/// OnTeamCreated(player, team) — end of TryCreateTeam.
pub fn created(world: &mut World, player: Entity, team: u64) {
    team_call(world, Hook::OnTeamCreated, player, team, 0, [0; 3]);
}

/// OnTeamLeave(team, player) — `leaveteam` before RemovePlayer.
pub fn leave(world: &mut World, team: u64, player: Entity) -> bool {
    team_call(world, Hook::OnTeamLeave, player, team, 0, [0; 3])
}

/// OnTeamAcceptInvite(team, player) / OnTeamRejectInvite(player, team) — `acceptinvite` /
/// `rejectinvite` for a known team.
pub fn answer_invite(world: &mut World, team: u64, player: Entity, accept: bool) -> bool {
    let hook = if accept { Hook::OnTeamAcceptInvite } else { Hook::OnTeamRejectInvite };
    team_call(world, hook, player, team, 0, [0; 3])
}

/// OnTeamKick(team, leader, target) — `kickmember`, a target other than the leader.
pub fn kick(world: &mut World, team: u64, leader: Entity, target: u64) -> bool {
    team_call(world, Hook::OnTeamKick, leader, team, target, [0; 3])
}

/// OnTeamMemberInvite(team, leader, target, offline) — `sendinvite` / `sendofflineinvite` once
/// the target qualifies.
pub fn member_invite(world: &mut World, team: u64, leader: Entity, target: u64, offline: bool) -> bool {
    team_call(world, Hook::OnTeamMemberInvite, leader, team, target, [offline as i32, 0, 0])
}

/// OnTeamMemberPromote(team, newLeader) — start of PlayerTeam.SetTeamLeader. Fires only while the
/// new leader's player entity exists (the hook site needs one).
pub fn member_promote(world: &mut World, team: u64, leader: u64) -> bool {
    if !subscribed(Hook::OnTeamMemberPromote) {
        return false;
    }
    let Some(p) = crate::teams::find_player(world, leader) else { return false };
    team_call(world, Hook::OnTeamMemberPromote, p, team, leader, [0; 3])
}

/// OnTeamDisband(team) / OnTeamDisbanded(team) — RelationshipManager.DisbandTeam, before and after
/// the removal (`value` = the last leader: the host rebuilds the removed team from it). Fires only
/// while that leader's player entity exists.
pub fn disband(world: &mut World, hook: Hook, team: u64, leader: u64) -> bool {
    if !subscribed(hook) {
        return false;
    }
    let Some(p) = crate::teams::find_player(world, leader) else { return false };
    team_call(world, hook, p, team, leader, [0; 3])
}

/// OnCupboardAuthorize(cupboard, player) for oneself, else OnCupboardAssign(cupboard, id,
/// player) — BuildingPrivlidge.AddAuthorize through Oxide's IOnCupboardAuthorize.
pub fn cupboard_authorize(world: &mut World, cupboard: Entity, player: Entity, target: u64) -> bool {
    let own = crate::teams::userid(world, player) == target;
    let hook = if own { Hook::OnCupboardAuthorize } else { Hook::OnCupboardAssign };
    subscribed(hook) && call(world, hook, cupboard, Some(player), Args { value: target, ..Args::default() })
}

/// OnCupboardDeauthorize / OnCupboardClearList(cupboard, player) — RemoveSelfAuthorize /
/// ClearList after CanAdministrate.
pub fn cupboard(world: &mut World, hook: Hook, cupboard: Entity, player: Entity) -> bool {
    subscribed(hook) && call(world, hook, cupboard, Some(player), Args::default())
}
