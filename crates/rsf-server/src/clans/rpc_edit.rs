//! port: ClanManager's editing RPCs — logo, color, MOTD, invites, membership, roles and notes.
//! Each first needs `CanModifyClan` (`CantModifyClanHere` otherwise), then the caller's clan.

use bevy_ecs::prelude::*;
use rsf_net::BYTES_MAX;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::ClanInfoRole;

use super::backend::Now;
use super::clan::role_from_proto;
use super::model::Role;
use super::rpc::{Call, Res, clan_info, db_err, get_checked, own_clan, read_err, reply, reply_with};
use super::{ClanResult, Clans, can_modify_clan, now, validator};

type Handler = fn(&mut World, &mut Call) -> Res;

pub fn handler(method: &str) -> Option<Handler> {
    Some(match method {
        "Server_SetLogo" => set_logo,
        "Server_SetColor" => set_color,
        "Server_SetMotd" => set_motd,
        "Server_Invite" => invite,
        "Server_CancelInvite" => cancel_invite,
        "Server_AcceptInvitation" => accept_invitation,
        "Server_CancelInvitation" => cancel_invitation,
        "Server_Kick" => kick,
        "Server_SetPlayerRole" => set_player_role,
        "Server_SetPlayerNotes" => set_player_notes,
        "Server_CreateRole" => create_role,
        "Server_UpdateRole" => update_role,
        "Server_DeleteRole" => delete_role,
        "Server_SwapRoles" => swap_roles,
        _ => return None,
    })
}

/// port: ClanManager.ValidateCanModifyClan — the refusal is answered here.
#[crate::probe::hit]
fn may_modify(world: &mut World, call: &Call, req: i32) -> Result<bool, String> {
    if can_modify_clan(world, call.player) {
        return Ok(true);
    }
    reply(world, call, req, ClanResult::CantModifyClanHere, None).map(|_| false)
}

/// The tail every edit shares: the caller's clan, `op` on it, the result with the clan's info.
fn on_own_clan(
    world: &mut World,
    call: &Call,
    req: i32,
    logo: bool,
    op: impl FnOnce(&mut super::backend::Backend, i64, Now) -> super::db::DbResult<ClanResult>,
) -> Res {
    let Some(id) = own_clan(world, call, req)? else { return Ok(()) };
    let t = now(world);
    let r = op(&mut world.resource_mut::<Clans>().backend, id, t).map_err(db_err)?;
    reply(world, call, req, r, Some((id, logo)))
}

/// port: ClanManager.Server_SetLogo — a PNG of at most 512×512.
#[crate::probe::hit]
fn set_logo(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let logo = call.read.game_bytes(BYTES_MAX).map_err(read_err)?.map(<[u8]>::to_vec);
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let Some(logo) = logo.filter(|l| crate::deployable::signs::access::is_valid_png(l, 512, 512)) else {
        return reply(world, call, req, ClanResult::InvalidLogo, None);
    };
    let by = call.steam_id;
    on_own_clan(world, call, req, true, |b, id, t| b.set_logo(id, &logo, by, t))
}

/// port: ClanManager.Server_SetColor — opaque colors only.
#[crate::probe::hit]
fn set_color(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let c = call.read.take(4).map_err(read_err)?;
    let color = i32::from_be_bytes([c[0], c[1], c[2], c[3]]);
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    if c[3] != u8::MAX {
        return reply(world, call, req, ClanResult::InvalidColor, None);
    }
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.set_color(id, color, by, t))
}

/// port: ClanManager.Server_SetMotd — no push notification (no companion server).
#[crate::probe::hit]
fn set_motd(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let motd = call.read.game_string_multiline(validator::MAX_MOTD_LENGTH).map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let motd = match validator::motd(&motd) {
        Ok(m) => m,
        Err(r) => return reply(world, call, req, r, None),
    };
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.set_motd(id, &motd, by, t))
}

/// port: ClanManager.Server_Invite
#[crate::probe::hit]
fn invite(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let who = call.read.u64().map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.invite(id, who, by, t))
}

/// port: ClanManager.Server_CancelInvite
#[crate::probe::hit]
fn cancel_invite(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let who = call.read.u64().map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.cancel_invite(id, who, by, t))
}

/// The invited clan's id, looked up (`Backend.Get(clanId)` + `CheckClanResult`).
fn invited_clan(world: &mut World, call: &mut Call) -> Result<Option<(i32, i64)>, String> {
    let req = call.read.i32().map_err(read_err)?;
    let clan_id = call.read.i64().map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(None);
    }
    Ok(get_checked(world, call, req, clan_id)?.map(|id| (req, id)))
}

/// port: ClanManager.Server_AcceptInvitation — the result without clan info.
#[crate::probe::hit]
fn accept_invitation(world: &mut World, call: &mut Call) -> Res {
    let Some((req, id)) = invited_clan(world, call)? else { return Ok(()) };
    let (me, t) = (call.steam_id, now(world));
    let r = world.resource_mut::<Clans>().backend.accept_invite(id, me, t).map_err(db_err)?;
    reply(world, call, req, r, None)
}

/// port: ClanManager.Server_CancelInvitation — declining one's own invitation.
#[crate::probe::hit]
fn cancel_invitation(world: &mut World, call: &mut Call) -> Res {
    let Some((req, id)) = invited_clan(world, call)? else { return Ok(()) };
    let (me, t) = (call.steam_id, now(world));
    let r = world.resource_mut::<Clans>().backend.cancel_invite(id, me, me, t).map_err(db_err)?;
    reply(world, call, req, r, None)
}

/// port: ClanManager.Server_Kick — leaving needs no clan table. A disbanding leave answers with
/// the clan as it was (vanilla's `IClan` outlives the cache).
#[crate::probe::hit]
fn kick(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let who = call.read.u64().map_err(read_err)?;
    if who != call.steam_id && !can_modify_clan(world, call.player) {
        return reply(world, call, req, ClanResult::CantModifyClanHere, None);
    }
    let Some(id) = own_clan(world, call, req)? else { return Ok(()) };
    let before = clan_info(world, id, false);
    let (by, t) = (call.steam_id, now(world));
    let r = world.resource_mut::<Clans>().backend.kick(id, who, by, t).map_err(db_err)?;
    let info = clan_info(world, id, false).or(before);
    reply_with(world, call, req, r, Some(info))
}

/// port: ClanManager.Server_SetPlayerRole
#[crate::probe::hit]
fn set_player_role(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let who = call.read.u64().map_err(read_err)?;
    let role = call.read.i32().map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.set_player_role(id, who, role, by, t))
}

/// port: ClanManager.Server_SetPlayerNotes
#[crate::probe::hit]
fn set_player_notes(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let who = call.read.u64().map_err(read_err)?;
    let notes = call.read.game_string_multiline(1024).map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let notes = match validator::player_note(&notes) {
        Ok(n) => n,
        Err(r) => return reply(world, call, req, r, None),
    };
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.set_player_notes(id, who, &notes, by, t))
}

/// port: ClanManager.Server_CreateRole — named, no permissions.
#[crate::probe::hit]
fn create_role(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let name = call.read.game_string(128).map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let role = match validator::clan_name(&name) {
        Ok(name) => Role { name, ..Default::default() },
        Err(r) => return reply(world, call, req, r, None),
    };
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.create_role(id, &role, by, t))
}

/// port: ClanManager.Server_UpdateRole — the role proto is read after the clan-table check.
#[crate::probe::hit]
fn update_role(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let proto: ClanInfoRole = call.read.game_proto(Limits::rpc()).map_err(read_err)?;
    let mut role = role_from_proto(&proto);
    match validator::clan_name(&role.name) {
        Ok(name) => role.name = name,
        Err(r) => return reply(world, call, req, r, None),
    }
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.update_role(id, &role, by, t))
}

/// port: ClanManager.Server_DeleteRole
#[crate::probe::hit]
fn delete_role(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let role = call.read.i32().map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |b, id, t| b.delete_role(id, role, by, t))
}

/// port: ClanManager.Server_SwapRoles
#[crate::probe::hit]
fn swap_roles(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let a = call.read.i32().map_err(read_err)?;
    let b = call.read.i32().map_err(read_err)?;
    if !may_modify(world, call, req)? {
        return Ok(());
    }
    let by = call.steam_id;
    on_own_clan(world, call, req, false, |be, id, t| be.swap_role_ranks(id, a, b, by, t))
}
