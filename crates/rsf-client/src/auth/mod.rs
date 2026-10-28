//! Where the GiveUserInformation identity and token come from. `steam` for vanilla servers (a real
//! session ticket is mandatory there, research/08 §3 Auth_Steam); `dev` for our own server.

#[cfg(feature = "steam")]
mod steam;

#[cfg(feature = "steam")]
pub use steam::SteamAuth;

use crate::error::Result;

/// Rust's Steam app id.
pub const RUST_APP_ID: u32 = 252490;

#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub userid: u64,
    pub username: String,
    /// GiveUserInformation field 7; vanilla needs 32..=512 bytes (ConnectionAuth.cs:60).
    pub token: Vec<u8>,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("userid", &self.userid)
            .field("username", &self.username)
            .field("token_len", &self.token.len())
            .finish()
    }
}

pub trait Auth {
    fn kind(&self) -> &'static str;

    /// Fresh credentials for one connection; a ticket must not be reused across connections.
    fn begin(&mut self) -> Result<Credentials>;

    /// Called every client tick while connected.
    fn pump(&mut self) {}

    /// The connection ended; release the ticket.
    fn end(&mut self) {}
}

/// No ticket: a fixed placeholder token our server's `dev` auth ignores. Vanilla rejects it at
/// Auth_Steam ("Steam Auth Failed").
#[derive(Debug, Clone)]
pub struct DevAuth {
    pub userid: u64,
    pub username: String,
}

impl DevAuth {
    pub const TOKEN: [u8; 32] = [0; 32];
}

impl Auth for DevAuth {
    fn kind(&self) -> &'static str {
        "dev"
    }

    fn begin(&mut self) -> Result<Credentials> {
        Ok(Credentials {
            userid: self.userid,
            username: self.username.clone(),
            token: Self::TOKEN.to_vec(),
        })
    }
}

/// A fake SteamID with a 32-byte zero ticket: only our local staging server's loopback-auth mod
/// (docs/design/BOTFARM.md) accepts it. Gotcha: not empty — vanilla's
/// `ConnectionAuth.OnNewConnection` rejects a ticket under 32 bytes ("Invalid Token") before
/// the Steam check the mod skips.
#[derive(Debug, Clone)]
pub struct LoopbackAuth {
    pub userid: u64,
    pub username: String,
}

impl LoopbackAuth {
    /// `76561190000000000 + i`: bot `i`'s SteamID (BOTFARM.md "Bot CLI").
    pub const BASE_ID: u64 = 76_561_190_000_000_000;
}

impl Auth for LoopbackAuth {
    fn kind(&self) -> &'static str {
        "loopback"
    }

    fn begin(&mut self) -> Result<Credentials> {
        Ok(Credentials {
            userid: self.userid,
            username: self.username.clone(),
            token: DevAuth::TOKEN.to_vec(),
        })
    }
}
