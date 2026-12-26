//! The team commands (`relationshipmanager.*`: `trycreateteam` is a `ServerVar`, the rest
//! `ServerUserVar`) and the manager's `TryCreateTeam` RPC. TODO: `addtoteam`, `forceaddtoteam`,
//! `fakeinvite`, `createAndAddToTeam`, `sleeptoggle`.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::{
    MAX_TEAM_SIZE, add_player, create_team, current_team, drop_invite, find, find_player, is_dead, remove_player,
    send_invite, set_leader, update, userid,
};
use crate::console_args::Args;
use crate::plugins::team_hooks as hooks;
use crate::entity::bounds::position;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex};

/// `StringPool.Get("TryCreateTeam")`.
const TRY_CREATE_TEAM: u32 = 2_865_758_366;
/// `sendinvite`'s reach.
const INVITE_DISTANCE: f32 = 7.0;
/// `GetLookingAtPlayer`'s layers.
const LOOK_MASK: i32 = 1_218_652_417;

/// Runs `relationshipmanager.<sub>`; `None` when it is not one of these (or not the caller's to run).
pub fn run(world: &mut World, player: Entity, sub: &str, args: &str, admin: bool) -> Option<Option<String>> {
    let a = Args::parse(args);
    let id = || a.uint64(0, 0);
    match sub {
        "trycreateteam" if admin => {
            if MAX_TEAM_SIZE == 0 {
                return Some(Some("Teams are disabled on this server".to_owned()));
            }
            try_create_team(world, player);
        }
        "promote" => promote(world, player),
        "promote_id" => promote_id(world, player, a.get(0)),
        "leaveteam" => leave_team(world, player),
        "acceptinvite" => answer_invite(world, player, id(), true),
        "rejectinvite" => answer_invite(world, player, id(), false),
        "kickmember" => kick_member(world, player, id()),
        "sendinvite" => send_invite_cmd(world, player, id()),
        "sendofflineinvite" => send_offline_invite(world, player, id()),
        _ => return None,
    }
    Some(None)
}

/// port: RelationshipManager.TryCreateTeam(RPCMessage) — `CallsPerSecond(1)`, on the manager.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> bool {
    if msg.name_id != TRY_CREATE_TEAM || crate::notify::contacts::manager(world) != Some(target) {
        return false;
    }
    if crate::entity::rpc_server::calls_per_second(world, player, TRY_CREATE_TEAM, 1) && MAX_TEAM_SIZE != 0 {
        try_create_team(world, player);
    }
    true
}

/// port: RelationshipManager.TryCreateTeam(BasePlayer)
#[crate::probe::hit]
fn try_create_team(world: &mut World, player: Entity) {
    if current_team(world, player) != 0 || hooks::create(world, player) {
        return;
    }
    let team = create_team(world);
    let leader = userid(world, player);
    if let Some(t) = world.resource_mut::<super::Teams>().find_mut(team) {
        t.leader = leader;
    }
    add_player(world, team, player);
    hooks::created(world, player, team);
}

/// The caller's team when it leads it.
fn led_team(world: &mut World, player: Entity) -> Option<u64> {
    let team = current_team(world, player);
    let leader = find(world, team)?.leader;
    (find_player(world, leader) == Some(player)).then_some(team)
}

/// port: RelationshipManager.promote_id — a living teammate (awake or asleep) becomes leader.
#[crate::probe::hit]
fn promote_id(world: &mut World, player: Entity, who: &str) {
    let team = current_team(world, player);
    if team == 0 {
        return;
    }
    if let Some(other) = crate::admin::find_awake_or_sleeping(world, who) {
        promote_mate(world, player, team, other);
    }
}

/// port: RelationshipManager.promote — the living teammate the leader looks at.
#[crate::probe::hit]
fn promote(world: &mut World, player: Entity) {
    let team = current_team(world, player);
    if team == 0 {
        return;
    }
    if let Some(other) = looking_at_player(world, player) {
        promote_mate(world, player, team, other);
    }
}

/// port: RelationshipManager.GetLookingAtPlayer
#[crate::probe::hit]
fn looking_at_player(world: &World, source: Entity) -> Option<Entity> {
    let (from, dir) = crate::entity::player_eyes::head_ray(world, source);
    let filter = rsf_physics::QueryFilter::mask(LOOK_MASK);
    let hit = world.resource::<crate::physics::Physics>().world.raycast(from, dir, 5.0, &filter)?;
    crate::entity::ext_port::raycast_hit_entity(world, hit.owner).filter(|&e| world.get::<Player>(e).is_some())
}

fn promote_mate(world: &mut World, player: Entity, team: u64, other: Entity) {
    if is_dead(world, other) || other == player || current_team(world, other) != team {
        return;
    }
    if find(world, team).is_some_and(|t| t.leader == userid(world, player)) {
        let id = userid(world, other);
        set_leader(world, team, id);
    }
}

/// port: RelationshipManager.leaveteam
#[crate::probe::hit]
fn leave_team(world: &mut World, player: Entity) {
    let team = current_team(world, player);
    if team != 0 && find(world, team).is_some() && !hooks::leave(world, team, player) {
        let id = userid(world, player);
        remove_player(world, team, id);
        update::clear_team(world, player);
    }
}

/// port: RelationshipManager.acceptinvite / rejectinvite — for a player in no team; an unknown
/// team clears the pending invite (`PlayerTeam.AcceptInvite` / `RejectInvite` otherwise).
#[crate::probe::hit]
fn answer_invite(world: &mut World, player: Entity, team: u64, accept: bool) {
    if current_team(world, player) != 0 {
        return;
    }
    if find(world, team).is_none() {
        return update::pending_invite(world, player, "", 0, 0);
    }
    if hooks::answer_invite(world, team, player, accept) {
        return;
    }
    let id = userid(world, player);
    if !accept {
        update::pending_invite(world, player, "", 0, 0);
        drop_invite(world, team, id);
    } else if drop_invite(world, team, id) {
        add_player(world, team, player);
        update::pending_invite(world, player, "", 0, 0);
    }
}

/// port: RelationshipManager.kickmember — the leader removes anyone but itself.
#[crate::probe::hit]
fn kick_member(world: &mut World, player: Entity, id: u64) {
    let Some(team) = led_team(world, player) else {
        return;
    };
    if userid(world, player) != id && !hooks::kick(world, team, player, id) {
        remove_player(world, team, id);
    }
}

/// port: RelationshipManager.sendinvite — the leader invites a teamless, non-NPC player (by net
/// id) within 7 m.
#[crate::probe::hit]
fn send_invite_cmd(world: &mut World, player: Entity, net_id: u64) {
    let Some(team) = led_team(world, player) else {
        return;
    };
    if net_id == 0 {
        return;
    }
    let Some(&other) = world.resource::<NetIndex>().0.get(&NetId(net_id)) else {
        return;
    };
    let is_player = world.get::<crate::entity::player::Player>(other).is_some();
    let npc = world.get::<crate::npc::Npc>(other).is_some();
    if !is_player || npc || other == player || current_team(world, other) != 0 {
        return;
    }
    let (a, b) = (position(world, other).unwrap_or_default(), position(world, player).unwrap_or_default());
    let id = userid(world, other);
    if crate::math::unity::distance_v(a, b) <= INVITE_DISTANCE && !hooks::member_invite(world, team, player, id, false) {
        send_invite(world, team, Some(other), id);
    }
}

/// port: RelationshipManager.sendofflineinvite — by SteamID, to a player found or not (the
/// client's `allowteaminvitesremoteplayers` is taken as its default, true).
#[crate::probe::hit]
fn send_offline_invite(world: &mut World, player: Entity, id: u64) {
    let Some(team) = led_team(world, player) else {
        return;
    };
    if id == 0 {
        return;
    }
    let other = find_player(world, id);
    let ok = other.is_none_or(|o| world.get::<crate::npc::Npc>(o).is_none() && current_team(world, o) == 0);
    if ok && !hooks::member_invite(world, team, player, id, true) {
        send_invite(world, team, other, id);
    }
}
