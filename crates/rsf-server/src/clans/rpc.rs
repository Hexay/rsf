//! port: ClanManager's `[RPC_Server]` handlers, reads and replies — the queries here, the edits in
//! `rpc_edit`. Every handler is `async`: a short read or a database error is logged and answered
//! with nothing, never a kick. Guards (`CallsPerSecond(3)`) run first, from surface.json.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{
    ClanActionResult, ClanInfo, ClanInvitations, ClanInvitationsInvitation, ClanLeaderboard, ClanLeaderboardEntry, ClanLog,
    ClanLogEntry, ClanScoreEvents, ClanScoreEventsEntry,
};

use super::backend::Found;
use super::{ClanResult, Clans, now, player, validator};
use crate::deployable::ctx::{Args, rpc_player, userid};
use crate::entity::rpc_server::RpcError;

/// `Server_GetLeaderboard`'s cache age, seconds.
const LEADERBOARD_CACHE: f32 = 30.0;
/// `GetLogs(100)` / `GetScoreEvents(100)`.
const LIST_LIMIT: i64 = 100;

/// A handler's exception: logged like vanilla's unobserved task exception.
pub type Res = Result<(), String>;

/// One call on the clan manager.
pub struct Call<'a> {
    pub player: Entity,
    pub manager: Entity,
    pub steam_id: u64,
    pub read: NetReader<'a>,
}

pub fn read_err(e: rsf_net::NetError) -> String {
    format!("Attempted to read past the end of the BufferStream ({e})")
}

pub fn db_err(e: rusqlite::Error) -> String {
    format!("clan backend: {e}")
}

type Handler = fn(&mut World, &mut Call) -> Res;

fn handler(method: &str) -> Option<Handler> {
    Some(match method {
        "Server_CreateClan" => create_clan,
        "Server_GetClan" => get_clan,
        "Server_GetLogs" => get_logs,
        "Server_GetScoreEvents" => get_score_events,
        "Server_GetInvitations" => get_invitations,
        "Server_GetLeaderboard" => get_leaderboard,
        "Server_GetClanMetadata" => get_clan_metadata,
        m => return super::rpc_edit::handler(m),
    })
}

/// A client RPC on the clan manager; `false` when the target is not one.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id).filter(|d| d.class == "ClanManager")
    else {
        return Ok(false);
    };
    let Some(run) = handler(decl.method) else {
        return Ok(false);
    };
    if !crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    // `if (!Clan.enabled || Backend == null) return;` — all but GetClanMetadata.
    if !world.contains_resource::<Clans>() && decl.method != "Server_GetClanMetadata" {
        return Ok(true);
    }
    let mut call = Call { player, manager: target, steam_id: userid(world, player), read: NetReader::new(&msg.args) };
    if let Err(e) = run(world, &mut call) {
        tracing::warn!(target: "rsf_server::validate", "ClanManager.{}: {e}", decl.method);
    }
    Ok(true)
}

/// port: ClanManager.BuildActionResult(int,ClanResult,IClan,bool) → `Client_ReceiveActionResult`; with `clan`, its info
/// (the logo only with `logo`).
/// port: ClanManager.BuildActionResult(int,ClanResult) — no `clan`.
#[crate::probe::hit]
pub fn reply(world: &mut World, call: &Call, request_id: i32, result: ClanResult, clan: Option<(i64, bool)>) -> Res {
    let info = clan.map(|(id, logo)| clan_info(world, id, logo));
    reply_with(world, call, request_id, result, info)
}

/// `BuildActionResult` with the clan as given (`Some(None)`: a clan no longer cached).
pub fn reply_with(world: &mut World, call: &Call, request_id: i32, result: ClanResult, info: Option<Option<ClanInfo>>) -> Res {
    let has_clan_info = info.is_some();
    let clan_info = info.flatten().map(Box::new);
    let r = ClanActionResult { request_id, result: result as i32, has_clan_info, clan_info };
    send(world, call, "Client_ReceiveActionResult", &r)
}

/// port: ClanInfoExtensions.ToProto(IClan) of a cached clan; the logo only with `logo`.
#[crate::probe::hit]
pub fn clan_info(world: &World, id: i64, logo: bool) -> Option<ClanInfo> {
    let clans = world.resource::<Clans>();
    let max = clans.backend.max_member_count;
    let mut info = clans.backend.clan(id)?.to_proto(max, |s| super::tracker::connected(world, s).is_some());
    if !logo {
        info.logo = None;
    }
    Some(info)
}

pub fn send<M: Message>(world: &mut World, call: &Call, name: &str, m: &M) -> Res {
    let bytes = m.to_bytes().map_err(|e| format!("{e}"))?;
    rpc_player(world, call.manager, call.player, name, Args(bytes));
    Ok(())
}

/// port: ClanManager.CheckClanResult — the failure is answered here.
#[crate::probe::hit]
pub fn check(world: &mut World, call: &Call, request_id: i32, found: Found) -> Result<Option<i64>, String> {
    match found {
        Ok(id) => Ok(Some(id)),
        Err(r) => reply(world, call, request_id, r, None).map(|_| None),
    }
}

/// `Backend.Get(clanId)` + `CheckClanResult`.
pub fn get_checked(world: &mut World, call: &Call, request_id: i32, clan_id: i64) -> Result<Option<i64>, String> {
    let t = now(world);
    let found = world.resource_mut::<Clans>().backend.get(clan_id, t).map_err(db_err)?;
    check(world, call, request_id, found)
}

/// The caller's own clan (`msg.player.clanId`).
pub fn own_clan(world: &mut World, call: &Call, request_id: i32) -> Result<Option<i64>, String> {
    let id = player::clan_id(world, call.player);
    get_checked(world, call, request_id, id)
}

/// port: ClanManager.Server_CreateClan
#[crate::probe::hit]
fn create_clan(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let name = call.read.game_string(256).map_err(read_err)?;
    let name = match validator::clan_name(&name) {
        Ok(n) => n,
        Err(r) => return reply(world, call, req, r, None),
    };
    let t = now(world);
    let found = world.resource_mut::<Clans>().backend.create(call.steam_id, &name, t).map_err(db_err)?;
    let Some(id) = check(world, call, req, found)? else { return Ok(()) };
    reply(world, call, req, ClanResult::Success, Some((id, false)))
}

/// port: ClanManager.Server_GetClan — refreshed when stale, with the logo.
#[crate::probe::hit]
fn get_clan(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let Some(id) = own_clan(world, call, req)? else { return Ok(()) };
    let t = now(world);
    world.resource_mut::<Clans>().backend.refresh_if_stale(id, t).map_err(db_err)?;
    reply(world, call, req, ClanResult::Success, Some((id, true)))
}

/// port: ClanManager.Server_GetLogs — `Client_ReceiveClanLogs` when allowed, then the result.
#[crate::probe::hit]
fn get_logs(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let Some(id) = own_clan(world, call, req)? else { return Ok(()) };
    let logs = world.resource::<Clans>().backend.logs(id, LIST_LIMIT, call.steam_id).map_err(db_err)?;
    let result = match logs {
        Ok(entries) => {
            let log_entries = entries
                .into_iter()
                .map(|e| {
                    let [arg1, arg2, arg3, arg4] = e.args;
                    ClanLogEntry { timestamp: e.timestamp, event_key: Some(e.event), arg1, arg2, arg3, arg4 }
                })
                .collect();
            send(world, call, "Client_ReceiveClanLogs", &ClanLog { clan_id: id, log_entries })?;
            ClanResult::Success
        }
        Err(r) => r,
    };
    reply(world, call, req, result, Some((id, false)))
}

/// port: ClanManager.Server_GetScoreEvents
#[crate::probe::hit]
fn get_score_events(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let Some(id) = own_clan(world, call, req)? else { return Ok(()) };
    let events = world.resource::<Clans>().backend.score_events(id, LIST_LIMIT, call.steam_id).map_err(db_err)?;
    let result = match events {
        Ok(events) => {
            let score_events = events
                .into_iter()
                .map(|e| {
                    let [arg1, arg2] = e.args;
                    ClanScoreEventsEntry {
                        timestamp: e.timestamp,
                        r#type: e.kind,
                        score: e.score,
                        multiplier: e.multiplier,
                        steam_id: e.steam_id,
                        other_steam_id: e.other_steam_id,
                        other_clan_id: e.other_clan_id,
                        arg1,
                        arg2,
                    }
                })
                .collect();
            send(world, call, "Client_ReceiveClanScoreEvents", &ClanScoreEvents { clan_id: id, score_events })?;
            ClanResult::Success
        }
        Err(r) => r,
    };
    reply(world, call, req, result, Some((id, false)))
}

/// port: ClanManager.Server_GetInvitations
#[crate::probe::hit]
fn get_invitations(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let list = world.resource::<Clans>().backend.list_invitations(call.steam_id).map_err(db_err)?;
    let invitations = list
        .into_iter()
        .map(|i| ClanInvitationsInvitation { clan_id: i.clan_id, recruiter: i.recruiter, timestamp: i.timestamp })
        .collect();
    send(world, call, "Client_ReceiveClanInvitations", &ClanInvitations { invitations })?;
    reply(world, call, req, ClanResult::Success, None)
}

/// port: ClanManager.Server_GetLeaderboard — read at most every 30 s.
#[crate::probe::hit]
fn get_leaderboard(world: &mut World, call: &mut Call) -> Res {
    let req = call.read.i32().map_err(read_err)?;
    let t = now(world);
    let stale = world.resource::<Clans>().leaderboard.as_ref().is_none_or(|(_, at)| t.real - at > LEADERBOARD_CACHE);
    if stale {
        let read = world.resource::<Clans>().backend.leaderboard().map_err(db_err)?;
        world.resource_mut::<Clans>().leaderboard = Some((read, t.real));
    }
    let entries: Vec<ClanLeaderboardEntry> = world.resource::<Clans>().leaderboard.as_ref().map_or_else(Vec::new, |(l, _)| {
        l.iter().map(|e| ClanLeaderboardEntry { clan_id: e.clan_id, name: e.name.clone(), score: e.score }).collect()
    });
    send(world, call, "Client_ReceiveClanLeaderboard", &ClanLeaderboard { entries })?;
    reply(world, call, req, ClanResult::Success, None)
}

/// port: ClanManager.Server_GetClanMetadata — name, member count and color, or "[unknown]".
#[crate::probe::hit]
fn get_clan_metadata(world: &mut World, call: &mut Call) -> Res {
    let clan_id = call.read.i64().map_err(read_err)?;
    let t = now(world);
    let found = match world.get_resource_mut::<Clans>() {
        Some(mut c) => c.backend.get(clan_id, t).map_err(db_err)?,
        None => return Err("Backend is null".into()),
    };
    let clans = world.resource::<Clans>();
    let (name, count, color) = match found.ok().and_then(|id| clans.backend.clan(id)) {
        Some(c) => (c.data.name.clone(), c.members.len() as i32, c.data.color),
        None => ("[unknown]".to_owned(), 0, -1),
    };
    let args = Args::new().u64(clan_id as u64).string(&name).i32(count).u32((color as u32).swap_bytes());
    rpc_player(world, call.manager, call.player, "Client_GetClanMetadataResponse", args);
    Ok(())
}
