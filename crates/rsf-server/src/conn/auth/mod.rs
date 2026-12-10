//! Authentication: the asynchronous half of `ConnectionAuth` (research/17 §1). A provider only
//! talks to Steam — begin/end a session, report `ValidateAuthTicketResponse`s — and every vanilla
//! decision on those reports lives sim-side in [`routine`]. `+rsf.auth` picks the provider:
//! `steam` (default, [`steam::SteamAuth`], Steamworks game server) or `dev` ([`DevAuth`]: trusts
//! the claimed SteamID; tests, replays, fuzz, swarms on loopback).

pub mod routine;
#[cfg(feature = "steam")]
pub mod steam;

use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

use bevy_ecs::prelude::*;

pub use routine::auth_poll;

use crate::net::ConnId;

/// `Rust.Platform.AuthResponse`: Steam's `EAuthSessionResponse` as `SteamPlatform.RemapAuthResponse`
/// folds it (research/17 §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthResponse {
    Ok,
    VacBanned,
    PublisherBanned,
    TimedOut,
    AuthTicketCanceled,
    AuthTicketAlreadyUsed,
    InvalidAuthSession,
    NetworkIdentityFailure,
    Invalid,
}

impl AuthResponse {
    /// The enum's `ToString()`, which `authStatusSteam` and kick reasons carry.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::VacBanned => "VACBanned",
            Self::PublisherBanned => "PublisherBanned",
            Self::TimedOut => "TimedOut",
            Self::AuthTicketCanceled => "AuthTicketCanceled",
            Self::AuthTicketAlreadyUsed => "AuthTicketAlreadyUsed",
            Self::InvalidAuthSession => "InvalidAuthSession",
            Self::NetworkIdentityFailure => "NetworkIdentityFailure",
            Self::Invalid => "Invalid",
        }
    }
}

/// One `ValidateAuthTicketResponse`: `owner` differs from `steamid` for a family-shared licence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketResponse {
    pub steamid: u64,
    pub owner: u64,
    pub response: AuthResponse,
}

/// The platform side of `PlatformService` that auth uses.
pub trait Auth: Send + Sync + 'static {
    /// `BeginAuthSession`; false when the ticket is refused outright.
    fn begin_session(&mut self, steamid: u64, ticket: &[u8]) -> bool;
    /// `EndAuthSession`.
    fn end_session(&mut self, steamid: u64);
    /// `BUpdateUserData(steamid, name, 0)`: the name in Steam's player list.
    fn update_user(&mut self, steamid: u64, name: &str);
    /// Runs the provider's callbacks: the responses since the last call, in arrival order.
    fn poll(&mut self) -> Vec<TicketResponse>;
}

/// Trusts the SteamID: every session is an immediate OK owned by the player. Loopback use only.
#[derive(Debug, Default)]
pub struct DevAuth {
    pending: VecDeque<u64>,
}

impl Auth for DevAuth {
    fn begin_session(&mut self, steamid: u64, _ticket: &[u8]) -> bool {
        self.pending.push_back(steamid);
        true
    }

    fn end_session(&mut self, steamid: u64) {
        self.pending.retain(|&s| s != steamid);
    }

    fn update_user(&mut self, _steamid: u64, _name: &str) {}

    fn poll(&mut self) -> Vec<TicketResponse> {
        self.pending
            .drain(..)
            .map(|s| TicketResponse {
                steamid: s,
                owner: s,
                response: AuthResponse::Ok,
            })
            .collect()
    }
}

/// The provider plus `Auth_Steam`'s waiting list and `ServerMgr.bannedPlayerNotices`.
#[derive(Resource)]
pub struct AuthProvider {
    pub provider: Box<dyn Auth>,
    /// Connections in `Auth_Steam.Run`'s wait, with when it started.
    waiting: Vec<(ConnId, Duration)>,
    /// Connections past Auth_Steam, with `AuthorisationRoutine`'s next step (`routine::advance`).
    routine: Vec<(ConnId, routine::Step)>,
    banned_notices: BTreeSet<u64>,
}

impl AuthProvider {
    pub fn new(provider: Box<dyn Auth>) -> Self {
        Self {
            provider,
            waiting: Vec::new(),
            routine: Vec::new(),
            banned_notices: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthKind {
    Steam,
    Dev,
}

/// `rsf.auth`, `server.authtimeout`, `server.strictauth_steam` (ConVar/Server.cs defaults).
#[derive(Debug, Clone)]
pub struct AuthConvars {
    pub kind: AuthKind,
    /// Seconds a connection has to authenticate before "Authentication Timed Out".
    pub timeout: i32,
    /// Kick on Steam's `TimedOut` instead of letting auth level 0 through.
    pub strict_steam: bool,
}

impl Default for AuthConvars {
    fn default() -> Self {
        Self {
            kind: AuthKind::Steam,
            timeout: 60,
            strict_steam: false,
        }
    }
}

impl AuthConvars {
    pub fn owns(name: &str) -> bool {
        matches!(
            name,
            "rsf.auth" | "server.authtimeout" | "server.strictauth_steam"
        )
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "rsf.auth" => {
                self.kind = match value.to_ascii_lowercase().as_str() {
                    "steam" => AuthKind::Steam,
                    "dev" => AuthKind::Dev,
                    _ => return Err("want steam or dev".into()),
                }
            }
            "server.authtimeout" => self.timeout = value.parse().map_err(|e| format!("{e}"))?,
            "server.strictauth_steam" => {
                self.strict_steam =
                    crate::config::parse_bool(value).ok_or_else(|| "not a bool".to_owned())?
            }
            _ => return Err("unknown auth setting".into()),
        }
        Ok(())
    }
}
