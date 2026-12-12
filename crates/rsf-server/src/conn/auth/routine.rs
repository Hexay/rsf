//! `ConnectionAuth.AuthorisationRoutine` from Auth_Steam on (research/17 §1): the wait for Steam's
//! ticket response and its verdict, responses for connections past the wait, the session's end,
//! and the global `server.authtimeout`. After Steam, the routine's other steps (EAC, central bans,
//! Nexus, premium) each take a frame (see [`advance`]) and finish at once: none is configured here.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::{AuthProvider, AuthResponse, TicketResponse};
use crate::config::ServerConfig;
use crate::conn::chat::{broadcast, escape_rich_text};
use crate::conn::handshake::{approve, reject, reject_private};
use crate::conn::{Connection, connection, connection_mut, kick};
use crate::net::ConnId;
use crate::sim::SimTime;

/// `Auth_Steam.Run`'s hard-coded wait for a ticket response.
pub const STEAM_WAIT: Duration = Duration::from_secs(30);

fn end_session(world: &mut World, steamid: u64) {
    world
        .resource_mut::<AuthProvider>()
        .provider
        .end_session(steamid);
}

/// port: Auth_Steam.Run (start) — `BeginPlayerSession`, then wait for `ValidateConnecting`.
#[crate::probe::hit]
pub fn begin(world: &mut World, conn: ConnId) {
    let Some(mut c) = connection_mut(world, conn) else {
        return;
    };
    c.auth_status_steam.clear();
    let (userid, token) = (c.user.userid, c.user.token.clone());
    let begun = world
        .resource_mut::<AuthProvider>()
        .provider
        .begin_session(userid, &token);
    if !begun {
        return reject(world, conn, "Steam Auth Failed");
    }
    let now = world.resource::<SimTime>().now;
    world.resource_mut::<AuthProvider>().waiting.push((conn, now));
}

/// port: SteamPlatform.Update (RunCallbacks) + Auth_Steam.Run's per-frame wait — every response,
/// then each wait that has a status or ran out of time.
#[crate::probe::hit]
pub fn auth_poll(world: &mut World) {
    let responses = world.resource_mut::<AuthProvider>().provider.poll();
    for r in responses {
        on_validate_auth_ticket_response(world, r);
    }
    let now = world.resource::<SimTime>().now;
    let done: Vec<ConnId> = world
        .resource::<AuthProvider>()
        .waiting
        .iter()
        .filter(|&&(c, started)| {
            let answered = connection(world, c).is_none_or(|c| !c.auth_status_steam.is_empty());
            answered || now.saturating_sub(started) >= STEAM_WAIT
        })
        .map(|w| w.0)
        .collect();
    for conn in done {
        world
            .resource_mut::<AuthProvider>()
            .waiting
            .retain(|w| w.0 != conn);
        finish_steam(world, conn);
    }
}

/// port: Auth_Steam.Run (outcome) — every reject ends the session; "ok" updates Steam's player
/// list, then the rest of `AuthorisationRoutine` ([`advance`]).
#[crate::probe::hit]
fn finish_steam(world: &mut World, conn: ConnId) {
    let Some(c) = connection(world, conn) else {
        return;
    };
    let (userid, status, name) = (c.user.userid, c.auth_status_steam.clone(), c.user.username.clone());
    match status.as_str() {
        "" => reject(world, conn, "Steam Auth Timeout: No auth response"),
        "banned" | "gamebanned" | "vacbanned" => {
            reject(world, conn, &format!("Steam Auth: {status}"))
        }
        "ok" => {
            // TODO censorplayerlist (default true): vanilla sends RandomUsernames.Get(userid + Random.Range(0, 100000)).
            world
                .resource_mut::<AuthProvider>()
                .provider
                .update_user(userid, &name);
            if window_replay(world) {
                let mut step = Some(Step::Eac);
                while let Some(s) = step {
                    step = run_step(world, conn, s);
                }
            } else {
                world.resource_mut::<AuthProvider>().routine.push((conn, Step::Eac));
            }
            return;
        }
        _ => reject_private(
            world,
            conn,
            "Steam Auth Failed",
            Some(&format!("Steam Auth Error: {status}")),
        ),
    }
    end_session(world, userid);
}

/// `AuthorisationRoutine`'s steps after Auth_Steam, in order; `Approve` is its tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Eac,
    CentralizedBans,
    Nexus,
    Premium,
    Approve,
}

/// port: ConnectionAuth.AuthorisationRoutine — one step per connection per frame: each
/// `yield return StartCoroutine(Auth_X.Run)` whose child ends without yielding resumes the routine
/// the next frame (every det join: Approved 5 frames after GiveUserInformation). Runs before
/// [`auth_poll`], so a routine Steam finished this frame starts next frame; never in a split step.
// TODO(exact): a Steam answer after the start frame (a real ticket wait) resuming the routine the frame after is unverified
#[crate::probe::hit]
pub fn advance(world: &mut World) {
    let due = std::mem::take(&mut world.resource_mut::<AuthProvider>().routine);
    for (conn, step) in due {
        if let Some(next) = run_step(world, conn, step) {
            world.resource_mut::<AuthProvider>().routine.push((conn, next));
        }
    }
}

/// One step; the next, or `None` once approved.
fn run_step(world: &mut World, conn: ConnId, step: Step) -> Option<Step> {
    Some(match step {
        Step::Eac => auth_eac(),
        Step::CentralizedBans => auth_centralized_bans(),
        Step::Nexus => auth_nexus(),
        Step::Premium => auth_premium(),
        Step::Approve => {
            approve(world, conn);
            return None;
        }
    })
}

/// A pinned window replay off lockstep: the replay connects a joiner so that its Ready lands at
/// vanilla's recorded Ready (tools/replay multi_drive.rs `connect_at`, an instant handshake), whose
/// time already holds the routine's frames, so the routine runs through at once there.
fn window_replay(world: &World) -> bool {
    !world.contains_resource::<crate::determinism::start::StartFrame>() && world.resource::<ServerConfig>().pins.is_some()
}

/// port: Auth_EAC.Run — `usePerPlayerRequiredSystemConfig` off (its default); the server is
/// insecure (no EAC), so `EACServer.OnJoinGame` sets `authStatusEAC` at once.
#[crate::probe::hit]
fn auth_eac() -> Step {
    Step::CentralizedBans
}

/// port: Auth_CentralizedBans.Run — `server.bansServerEndpoint` "" (its default): no request.
// TODO(exact): an http bans endpoint (owner and user lookups, bansServerFailureMode)
#[crate::probe::hit]
fn auth_centralized_bans() -> Step {
    Step::Nexus
}

/// port: Auth_Nexus.Run — `NexusServer.Started` false: no Nexus.
#[crate::probe::hit]
fn auth_nexus() -> Step {
    Step::Premium
}

/// port: Auth_PremiumServer.Run — `server.premium` false (its default).
// TODO(exact): a premium server's player check
#[crate::probe::hit]
fn auth_premium() -> Step {
    Step::Approve
}

/// port: Auth_Steam.ValidateConnecting — the first waiting connection with this SteamID takes the
/// response; false when none waits.
#[crate::probe::hit]
fn validate_connecting(world: &mut World, r: TicketResponse) -> bool {
    let waiting: Vec<ConnId> = world.resource::<AuthProvider>().waiting.iter().map(|w| w.0).collect();
    let Some(conn) = waiting
        .into_iter()
        .find(|&c| connection(world, c).is_some_and(|c| c.user.userid == r.steamid))
    else {
        return false;
    };
    let banned = crate::users::is_banned(world, r.owner) || crate::users::is_banned(world, r.steamid);
    let strict = world.resource::<ServerConfig>().auth.strict_steam;
    let Some(mut c) = connection_mut(world, conn) else {
        return false;
    };
    c.owner_id = r.owner;
    let status = match r.response {
        _ if banned => "banned",
        AuthResponse::Ok => "ok",
        AuthResponse::VacBanned => "vacbanned",
        AuthResponse::PublisherBanned => "gamebanned",
        AuthResponse::TimedOut if !strict && c.auth_level == 0 && c.user.os != "editor" => {
            tracing::warn!(
                "Steam Auth Timeout: AuthResponse.TimedOut for {} / {} - bypassing since strictauth_steam is false",
                r.steamid,
                r.owner
            );
            "ok"
        }
        other => other.name(),
    };
    c.auth_status_steam = status.to_owned();
    true
}

/// port: ServerMgr.OnValidateAuthTicketResponse — a response nobody waits for: Steam revoking a
/// connected player's session (ticket cancelled when its Steam quits, a VAC or publisher ban).
#[crate::probe::hit]
fn on_validate_auth_ticket_response(world: &mut World, r: TicketResponse) {
    // RustPlatformHooks.AuthSessionValidated's Analytics.Azure.OnSteamAuth guid: see determinism::det_ids
    crate::determinism::det_ids::next_guid(world);
    if validate_connecting(world, r) {
        return;
    }
    let found = world
        .query::<&Connection>()
        .iter(world)
        .filter(|c| c.user.userid == r.steamid)
        .min_by_key(|c| c.id)
        .map(|c| (c.id, c.addr, c.user.username.clone()));
    let status = r.response.name();
    let Some((conn, addr, username)) = found else {
        tracing::warn!("Steam gave us a {status} ticket response for unconnected id {}", r.steamid);
        return;
    };
    match r.response {
        AuthResponse::Ok => {
            tracing::warn!("Steam gave us a 'ok' ticket response for already connected id {}", r.steamid);
            return;
        }
        AuthResponse::TimedOut => return,
        // The guard records the notice: one per SteamID.
        AuthResponse::VacBanned | AuthResponse::PublisherBanned
            if world.resource_mut::<AuthProvider>().banned_notices.insert(r.steamid) =>
        {
            let line = format!("Kicking {} (banned by anticheat)", escape_rich_text(&username));
            broadcast(world, &line, "SERVER", "#fff");
        }
        _ => {}
    }
    tracing::info!("Kicking {}/{}/{username} (Steam Status \"{status}\")", addr.ip(), r.steamid);
    if let Some(mut c) = connection_mut(world, conn) {
        c.auth_status_steam = status.to_owned();
    }
    kick(world, conn, &format!("Steam: {status}"));
}

/// port: ServerMgr.OnDisconnected (auth part) — leave the wait; a session Steam validated ends.
#[crate::probe::hit]
pub fn on_disconnect(world: &mut World, conn: ConnId) {
    world
        .resource_mut::<AuthProvider>()
        .waiting
        .retain(|w| w.0 != conn);
    // each step's `!connection.active || connection.rejected` exit
    world
        .resource_mut::<AuthProvider>()
        .routine
        .retain(|w| w.0 != conn);
    if let Some(c) = connection(world, conn)
        && c.auth_status_steam == "ok"
    {
        let userid = c.user.userid;
        end_session(world, userid);
    }
}

/// port: ServerMgr.DoTick (auth part) — unauthenticated for `server.authtimeout` seconds. Vanilla
/// checks at `server.tickrate`; this runs on the 1 Hz Housekeeping.
#[crate::probe::hit]
pub fn kick_auth_timed_out(world: &mut World) {
    let now = world.resource::<SimTime>().now.as_secs_f32();
    let timeout = world.resource::<ServerConfig>().auth.timeout as f32;
    let mut late: Vec<ConnId> = world
        .query::<&Connection>()
        .iter(world)
        .filter(|c| !c.is_authenticated() && now - c.connected_at.as_secs_f32() >= timeout)
        .map(|c| c.id)
        .collect();
    late.sort();
    for conn in late {
        kick(world, conn, "Authentication Timed Out");
    }
}
