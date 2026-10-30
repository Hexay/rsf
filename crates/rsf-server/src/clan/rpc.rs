//! ClanManager's `[RPC_Server]` handlers (`CallsPerSecond(3)` each): every request carries an id
//! and is answered with `Client_ReceiveActionResult` (vanilla's `ClanResult`, and the clan when
//! the handler had one), the queries first sending their list. Off while `clan.enabled` is off.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult, RpcMessage, sanitize};
use rsf_proto::{Limits, Message};

use super::backend::{Clan, Clans};
use super::{ClanResult, can_modify_clan, clan_id_of, enabled, info, max_member_count, timestamp, validate};
use crate::entity::player::Player;
use crate::entity::rpc_server::{RpcError, calls_per_second};
use crate::notify::rpc_to_player;

const RPCS: &[(u32, &str)] = &[
    (3_593_616_087, "Server_AcceptInvitation"),
    (73_135_447, "Server_CancelInvitation"),
    (785_874_715, "Server_CancelInvite"),
    (4_017_901_233, "Server_CreateClan"),
    (835_697_933, "Server_CreateRole"),
    (3_966_624_879, "Server_DeleteRole"),
    (4_071_826_018, "Server_GetClan"),
    (2_338_234_158, "Server_GetClanMetadata"),
    (507_204_008, "Server_GetInvitations"),
    (1_953_068_009, "Server_GetLeaderboard"),
    (3_858_074_978, "Server_GetLogs"),
    (558_876_504, "Server_GetScoreEvents"),
    (1_782_867_876, "Server_Invite"),
    (3_093_528_332, "Server_Kick"),
    (2_235_419_116, "Server_SetColor"),
    (1_189_444_132, "Server_SetLogo"),
    (4_088_477_037, "Server_SetMotd"),
    (285_489_852, "Server_SetPlayerNotes"),
    (3_232_449_870, "Server_SetPlayerRole"),
    (738_181_899, "Server_SwapRoles"),
    (1_548_667_516, "Server_UpdateRole"),
];

/// `ClanManager.LogoSize`.
const LOGO_SIZE: i32 = 512;
/// `_sinceLastLeaderboardUpdate > 30f`.
const LEADERBOARD_TTL: f32 = 30.0;

/// One request: who asked, from which manager, with which id.
struct Req {
    cm: Entity,
    player: Entity,
    userid: u64,
    id: i32,
}

pub(super) fn on_rpc(world: &mut World, player: Entity, cm: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(&(_, name)) = RPCS.iter().find(|(id, _)| *id == msg.name_id) else {
        return Ok(false);
    };
    if !calls_per_second(world, player, msg.name_id, 3) {
        return Ok(true);
    }
    if name != "Server_GetClanMetadata" && !enabled(world) {
        return Ok(true);
    }
    super::ensure(world);
    world.resource_mut::<Clans>().max_members = max_member_count(world);
    let mut r = NetReader::new(&msg.args);
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let res = if name == "Server_GetClanMetadata" {
        r.i64().map(|id| metadata(world, cm, player, id))
    } else {
        r.i32().and_then(|id| handle(world, Req { cm, player, userid, id }, name, r))
    };
    res.map(|()| true).map_err(|_| RpcError::InHandler(name))
}

fn send<M: Message>(world: &mut World, q: &Req, rpc: &str, m: &M) {
    match m.to_bytes() {
        Ok(args) => rpc_to_player(world, q.cm, q.player, rpc, args),
        Err(e) => tracing::error!("encoding {rpc}: {e}"),
    }
}

/// `Client_ReceiveActionResult` — with `clan` (its logo when `logo`) when given.
fn reply(world: &mut World, q: &Req, result: ClanResult, clan: Option<Clan>, logo: bool) {
    let msg = info::action_result(world, q.id, result, clan, logo);
    send(world, q, "Client_ReceiveActionResult", &msg);
}

fn clan(world: &World, id: i64) -> Result<Clan, ClanResult> {
    world.resource::<Clans>().get(id).cloned()
}

/// port: ClanManager.CheckClanResult — the clan, or its failure answered.
fn found(world: &mut World, q: &Req, id: i64) -> Option<Clan> {
    clan(world, id).map_err(|r| reply(world, q, r, None, false)).ok()
}

/// port: ClanManager.ValidateCanModifyClan
fn may_modify(world: &mut World, q: &Req) -> bool {
    let ok = can_modify_clan(world);
    if !ok {
        reply(world, q, ClanResult::CantModifyClanHere, None, false);
    }
    ok
}

/// An operation on the asker's (or `id`'s) clan, answered with the clan after it (`with_clan`).
fn op(world: &mut World, q: &Req, id: i64, with_clan: bool, f: impl FnOnce(&mut Clans, i64) -> ClanResult) {
    let Some(before) = found(world, q, id) else { return };
    let now = timestamp(world);
    let result = f(&mut *world.resource_mut::<Clans>(), now);
    let after = clan(world, id).ok().or(Some(before)).filter(|_| with_clan);
    reply(world, q, result, after, false);
}

fn handle(world: &mut World, q: Req, name: &str, mut r: NetReader) -> NetResult<()> {
    let own = clan_id_of(world, q.userid);
    let by = q.userid;
    match name {
        "Server_CreateClan" => create(world, &q, &r.string()?),
        "Server_GetClan" => {
            if let Some(c) = found(world, &q, own) {
                reply(world, &q, ClanResult::Success, Some(c), true);
            }
        }
        "Server_GetLogs" | "Server_GetScoreEvents" => query_log(world, &q, own, name == "Server_GetLogs"),
        "Server_GetInvitations" => {
            let list = info::invitations(&world.resource::<Clans>(), by);
            send(world, &q, "Client_ReceiveClanInvitations", &list);
            reply(world, &q, ClanResult::Success, None, false);
        }
        "Server_GetLeaderboard" => leaderboard(world, &q),
        "Server_SetLogo" => {
            let logo = r.bytes_with_size(rsf_net::MAX_WRITE_BYTES as u32)?;
            if !may_modify(world, &q) {
                return Ok(());
            }
            if !crate::deployable::signs::access::is_valid_png(&logo, LOGO_SIZE, LOGO_SIZE) {
                return Ok(reply(world, &q, ClanResult::InvalidLogo, None, false));
            }
            let Some(_) = found(world, &q, own) else { return Ok(()) };
            let now = timestamp(world);
            let result = world.resource_mut::<Clans>().set_logo(own, &logo, by, now);
            let c = clan(world, own).ok();
            reply(world, &q, result, c, true);
        }
        "Server_SetColor" => {
            let rgba = [r.u8()?, r.u8()?, r.u8()?, r.u8()?];
            if may_modify(world, &q) {
                if rgba[3] != u8::MAX {
                    return Ok(reply(world, &q, ClanResult::InvalidColor, None, false));
                }
                op(world, &q, own, true, |c, now| c.set_color(own, rgba, by, now));
            }
        }
        "Server_SetMotd" => {
            let text = sanitize(&r.string()?, 4096, true);
            if may_modify(world, &q) {
                match validate::motd(&text) {
                    Err(e) => reply(world, &q, e, None, false),
                    Ok(m) => op(world, &q, own, true, |c, now| c.set_motd(own, &m, by, now)),
                }
            }
        }
        "Server_Invite" | "Server_CancelInvite" => {
            let who = r.u64()?;
            if may_modify(world, &q) {
                match name == "Server_Invite" {
                    true => op(world, &q, own, true, |c, now| c.invite(own, who, by, now)),
                    false => op(world, &q, own, true, |c, now| c.cancel_invite(own, who, by, now)),
                }
            }
        }
        "Server_AcceptInvitation" | "Server_CancelInvitation" => {
            let id = r.i64()?;
            if may_modify(world, &q) {
                match name == "Server_AcceptInvitation" {
                    true => op(world, &q, id, false, |c, now| c.accept_invite(id, by, now)),
                    false => op(world, &q, id, false, |c, now| c.cancel_invite(id, by, by, now)),
                }
            }
        }
        "Server_Kick" => {
            let who = r.u64()?;
            if who != by && !can_modify_clan(world) {
                return Ok(reply(world, &q, ClanResult::CantModifyClanHere, None, false));
            }
            op(world, &q, own, true, |c, now| c.kick(own, who, by, now));
        }
        "Server_SetPlayerRole" => {
            let (who, role) = (r.u64()?, r.i32()?);
            if may_modify(world, &q) {
                op(world, &q, own, true, |c, now| c.set_player_role(own, who, role, by, now));
            }
        }
        "Server_SetPlayerNotes" => {
            let (who, text) = (r.u64()?, sanitize(&r.string()?, 1024, true));
            if may_modify(world, &q) {
                match validate::player_note(&text) {
                    Err(e) => reply(world, &q, e, None, false),
                    Ok(n) => op(world, &q, own, true, |c, now| c.set_player_notes(own, who, &n, by, now)),
                }
            }
        }
        "Server_CreateRole" => {
            let text = sanitize(&r.string()?, 128, false);
            if may_modify(world, &q) {
                match validate::name(&text) {
                    Err(e) => reply(world, &q, e, None, false),
                    Ok(n) => op(world, &q, own, true, |c, now| c.create_role(own, &n, by, now)),
                }
            }
        }
        "Server_UpdateRole" => {
            if !may_modify(world, &q) {
                return Ok(());
            }
            let proto = r.proto::<rsf_proto::generated::protobuf::ClanInfoRole>(Limits::rpc())?;
            let mut role = info::role_from_proto(&proto);
            match validate::name(&role.name) {
                Err(e) => reply(world, &q, e, None, false),
                Ok(n) => {
                    role.name = n;
                    op(world, &q, own, true, |c, now| c.update_role(own, &role, by, now));
                }
            }
        }
        "Server_DeleteRole" => {
            let role = r.i32()?;
            if may_modify(world, &q) {
                op(world, &q, own, true, |c, now| c.delete_role(own, role, by, now));
            }
        }
        _ => {
            let (a, b) = (r.i32()?, r.i32()?);
            if may_modify(world, &q) {
                op(world, &q, own, true, |c, now| c.swap_role_ranks(own, a, b, by, now));
            }
        }
    }
    Ok(())
}

/// port: ClanManager.Server_CreateClan — a valid name, then the backend's create.
fn create(world: &mut World, q: &Req, raw: &str) {
    let name = match validate::name(&sanitize(raw, 256, false)) {
        Ok(n) => n,
        Err(e) => return reply(world, q, e, None, false),
    };
    let now = timestamp(world);
    match world.resource_mut::<Clans>().create(q.userid, &name, now) {
        Ok(id) => {
            let c = clan(world, id).ok();
            reply(world, q, ClanResult::Success, c, false);
        }
        Err(e) => reply(world, q, e, None, false),
    }
}

/// port: ClanManager.Server_GetLogs / Server_GetScoreEvents — the list when the role may see it.
fn query_log(world: &mut World, q: &Req, own: i64, logs: bool) {
    let Some(c) = found(world, q, own) else { return };
    let allowed = match logs {
        true => c.check_role(q.userid, |r| r.can_access_logs),
        false => c.check_role(q.userid, |r| r.can_access_score_events),
    };
    if allowed {
        match logs {
            true => send(world, q, "Client_ReceiveClanLogs", &info::logs(&c)),
            false => send(world, q, "Client_ReceiveClanScoreEvents", &info::score_events(&c)),
        }
    }
    let result = if allowed { ClanResult::Success } else { ClanResult::NoPermission };
    reply(world, q, result, Some(c), false);
}

/// port: ClanManager.Server_GetLeaderboard — the top clans, cached 30 s.
fn leaderboard(world: &mut World, q: &Req) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let stale = world.resource::<Clans>().leaderboard.as_ref().is_none_or(|(t, _)| now - t > LEADERBOARD_TTL);
    if stale {
        let top = info::top_clans(&world.resource::<Clans>());
        world.resource_mut::<Clans>().leaderboard = Some((now, top));
    }
    let top = world.resource::<Clans>().leaderboard.clone().map(|l| l.1).unwrap_or_default();
    send(world, q, "Client_ReceiveClanLeaderboard", &info::leaderboard(&top));
    reply(world, q, ClanResult::Success, None, false);
}

/// port: ClanManager.Server_GetClanMetadata — `(clanId, name, memberCount, Color32)`, or
/// "[unknown]" in white.
fn metadata(world: &mut World, cm: Entity, player: Entity, id: i64) {
    let (name, count, color) = match world.get_resource::<Clans>().and_then(|c| c.get(id).ok()) {
        Some(c) => (c.name.clone(), c.members.len() as i32, c.color.to_be_bytes()),
        None => ("[unknown]".to_owned(), 0, [u8::MAX; 4]),
    };
    let mut args = id.to_le_bytes().to_vec();
    args.extend_from_slice(&(name.len() as u32).to_le_bytes());
    args.extend_from_slice(name.as_bytes());
    args.extend_from_slice(&count.to_le_bytes());
    args.extend_from_slice(&color);
    rpc_to_player(world, cm, player, "Client_GetClanMetadataResponse", args);
}
