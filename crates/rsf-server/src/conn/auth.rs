//! Pluggable authentication: the asynchronous part of `ConnectionAuth.AuthorisationRoutine`
//! (Auth_Steam → Auth_EAC → bans → Nexus → premium). The synchronous checks around it stay in
//! `handshake`. `DevAuth` (M1) trusts the claimed SteamID; a `steam` provider must validate the
//! ticket before any non-local exposure (docs/design/M1.md).

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use super::UserInfo;
use super::handshake::{approve, reject};
use crate::net::ConnId;

pub trait Auth: Send + Sync + 'static {
    /// Start authenticating; the outcome comes back through [`Auth::poll`], maybe much later.
    fn begin(&mut self, conn: ConnId, user: &UserInfo);
    /// The connection is gone: drop any pending work for it.
    fn cancel(&mut self, conn: ConnId);
    /// Finished authentications, `Err(reason)` to reject with that reason.
    fn poll(&mut self) -> Vec<(ConnId, Result<(), String>)>;
}

/// Trusts the SteamID; no ticket check. For local swarms and tests only.
#[derive(Debug, Default)]
pub struct DevAuth {
    done: VecDeque<ConnId>,
}

impl Auth for DevAuth {
    fn begin(&mut self, conn: ConnId, _user: &UserInfo) {
        self.done.push_back(conn);
    }

    fn cancel(&mut self, conn: ConnId) {
        self.done.retain(|&c| c != conn);
    }

    fn poll(&mut self) -> Vec<(ConnId, Result<(), String>)> {
        self.done.drain(..).map(|c| (c, Ok(()))).collect()
    }
}

#[derive(Resource)]
pub struct AuthProvider(pub Box<dyn Auth>);

/// port: ConnectionAuth.AuthorisationRoutine (completion) — approve or reject what finished.
pub fn auth_poll(world: &mut World) {
    let results = world.resource_mut::<AuthProvider>().0.poll();
    for (conn, result) in results {
        match result {
            Ok(()) => approve(world, conn),
            Err(reason) => reject(world, conn, &reason),
        }
    }
}
