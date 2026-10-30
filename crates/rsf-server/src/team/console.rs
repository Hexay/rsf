//! The `relationshipmanager.*` team commands: the player ones (`ServerUserVar`: invite, accept,
//! reject, leave, kick, promote) and the admin ones (`ServerVar`). The commands that act on the
//! player under the crosshair (`promote`, `addtoteam`, `createandaddtoteam`) find nobody:
// TODO: RelationshipManager.GetLookingAtPlayer (5 m eye raycast against player colliders).

use bevy_ecs::prelude::*;

use super::update::{clear_pending_invite, clear_team, send_pending_invite};
use super::{Teams, add_player, add_player_id, create_team, current_team, max_team_size, player_entity, remove_player, set_leader};
use crate::console::Arg;
use crate::entity::Transform;
use crate::entity::player::{Player, life};

/// `sendinvite`'s reach.
const INVITE_RANGE: f32 = 7.0;
/// `PlayerTeam.SendInvite`: past this many pending invites the oldest goes.
const MAX_INVITES: usize = 8;

/// Whether `relationshipmanager.<sub>` is one of these commands this caller may run.
pub fn handles(sub: &str, admin: bool) -> bool {
    match sub {
        "promote" | "promote_id" | "leaveteam" | "acceptinvite" | "rejectinvite" | "kickmember" | "sendinvite"
        | "sendofflineinvite" => true,
        "trycreateteam" | "fakeinvite" | "addtoteam" | "forceaddtoteam" | "createandaddtoteam" => admin,
        _ => false,
    }
}

/// Runs a command `handles` took; the reply.
pub fn run(world: &mut World, player: Entity, sub: &str, arg: &Arg) -> Option<String> {
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else {
        return None;
    };
    let team = current_team(world, userid);
    let id_arg = arg.args.uint64(0, 0);
    match sub {
        "trycreateteam" if max_team_size(world) == 0 => return Some("Teams are disabled on this server".into()),
        "trycreateteam" => super::try_create_team(world, player),
        "promote_id" if team != 0 => promote_id(world, player, userid, team, arg),
        "leaveteam" if team != 0 && remove_player(world, team, userid) => clear_team(world, player),
        "acceptinvite" | "rejectinvite" if team == 0 => answer_invite(world, player, userid, id_arg, sub == "acceptinvite"),
        "kickmember" if is_leader(world, team, userid) && id_arg != userid => {
            remove_player(world, team, id_arg);
        }
        "sendinvite" if is_leader(world, team, userid) => send_invite(world, player, team, id_arg),
        "sendofflineinvite" if is_leader(world, team, userid) && id_arg != 0 => {
            let target = player_entity(world, id_arg);
            let free = target.is_none_or(|t| world.get::<Player>(t).is_some_and(|p| current_team(world, p.userid) == 0));
            if free {
                invite(world, team, target, id_arg);
            }
        }
        "fakeinvite" => {
            if world.get_resource::<Teams>().is_some_and(|t| t.teams.contains_key(&id_arg)) {
                invite(world, id_arg, Some(player), userid);
            }
        }
        "forceaddtoteam" => return Some(force_add(world, player, userid, arg)),
        _ => {}
    }
    Some(String::new())
}

fn is_leader(world: &World, team: u64, userid: u64) -> bool {
    world.get_resource::<Teams>().and_then(|t| t.teams.get(&team)).is_some_and(|t| t.leader == userid)
}

/// port: RelationshipManager.promote_id — another living member, by the leader.
fn promote_id(world: &mut World, player: Entity, userid: u64, team: u64, arg: &Arg) {
    let Some(target) = crate::admin::find_awake_or_sleeping(world, arg.args.get(0)) else {
        return;
    };
    let Some((tid, alive)) = world.get::<Player>(target).map(|p| (p.userid, p.lifestate == life::ALIVE)) else {
        return;
    };
    if alive && target != player && current_team(world, tid) == team && is_leader(world, team, userid) {
        set_leader(world, team, tid);
    }
}

/// port: RelationshipManager.acceptinvite / rejectinvite → PlayerTeam.AcceptInvite / RejectInvite;
/// an unknown team just clears the pending invite.
fn answer_invite(world: &mut World, player: Entity, userid: u64, team: u64, accept: bool) {
    let invited = world
        .get_resource::<Teams>()
        .and_then(|t| t.teams.get(&team))
        .map(|t| t.invites.contains(&userid));
    let Some(invited) = invited else {
        return clear_pending_invite(world, player);
    };
    if accept && !invited {
        return;
    }
    if let Some(tm) = world.resource_mut::<Teams>().teams.get_mut(&team) {
        tm.invites.retain(|&u| u != userid);
    }
    if accept {
        add_player(world, team, player);
    }
    clear_pending_invite(world, player);
}

/// port: RelationshipManager.sendinvite — a player (by net id) within 7 m, not an NPC, in no team.
fn send_invite(world: &mut World, player: Entity, team: u64, net_id: u64) {
    if net_id == 0 {
        return;
    }
    let Some(target) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(net_id)).copied() else {
        return;
    };
    let Some(tid) = world.get::<Player>(target).map(|p| p.userid) else {
        return;
    };
    let pos = |e: Entity| world.get::<Transform>(e).map(|t| t.position);
    let dist = |a: crate::math::Vec3, b: crate::math::Vec3| ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt();
    let near = matches!((pos(target), pos(player)), (Some(a), Some(b)) if dist(a, b) <= INVITE_RANGE);
    if target != player && current_team(world, tid) == 0 && near {
        invite(world, team, Some(target), tid);
    }
}

/// port: PlayerTeam.SendInvite — the invite kept (at most 8 + 1 pending) and shown to the
/// player, when the team's leader has a player.
fn invite(world: &mut World, team: u64, target: Option<Entity>, userid: u64) {
    let Some(tm) = world.get_resource::<Teams>().and_then(|t| t.teams.get(&team)).cloned() else {
        return;
    };
    let Some(leader) = player_entity(world, tm.leader) else {
        return;
    };
    let leader_name = world.get::<Player>(leader).map(|p| p.name.clone()).unwrap_or_default();
    if let Some(tm) = world.resource_mut::<Teams>().teams.get_mut(&team) {
        if tm.invites.len() > MAX_INVITES {
            tm.invites.remove(0);
        }
        if !tm.invites.contains(&userid) {
            tm.invites.push(userid);
        }
    }
    if let Some(t) = target {
        send_pending_invite(world, t, &leader_name, tm.leader, team);
    }
}

/// port: RelationshipManager.forceaddtoteam — `<steamid> [teamid]`: no team id means the
/// caller's (created with the caller as leader when it has none).
fn force_add(world: &mut World, player: Entity, userid: u64, arg: &Arg) -> String {
    if arg.args.0.is_empty() {
        return "Format is forceaddtoteam <steamid> <teamid>".into();
    }
    let who = arg.args.uint64(0, 0);
    let mut team = arg.args.uint64(1, 0);
    if team == 0 {
        if current_team(world, userid) == 0 {
            let id = create_team(world);
            if let Some(tm) = world.resource_mut::<Teams>().teams.get_mut(&id) {
                tm.leader = userid;
            }
            add_player(world, id, player);
            if userid == who {
                return "Created a new team".into();
            }
        }
        team = current_team(world, userid);
    }
    if !world.resource::<Teams>().teams.contains_key(&team) {
        return format!("No team with ID {team} exists");
    }
    let old = current_team(world, who);
    if old == team {
        return format!("{who} is already in team {team}");
    }
    if old != 0 {
        remove_player(world, old, who);
    }
    add_player_id(world, team, who);
    format!("Added {who} to team {team}")
}
