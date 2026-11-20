//! The Steamworks game-server provider (research/17 §2): anonymous logon, `Authentication` mode
//! (vanilla's insecure mode 2), no master-server advertising. Steam gets the "shared" query port
//! and is never fed `HandleIncomingPacket`, so it opens no socket and `net::query` keeps A2S.
//! Callbacks run from `Auth::poll`, i.e. once per sim frame, non-blocking (manual dispatch).

use std::ffi::CString;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use steamworks::{
    AuthSessionValidateError as E, CallbackResult, QUERY_PORT_SHARED, Server, ServerMode, SteamId,
};
use steamworks_sys as sys;

use super::{Auth, AuthResponse, TicketResponse};

pub const RUST_APP_ID: u32 = 252490;

pub struct SteamAuth {
    server: Server,
}

impl SteamAuth {
    /// port: SteamPlatform.StartSteamServer — `version` is the network protocol.
    /// Gotcha: sets the process environment, so call it before any other thread starts.
    /// port: SteamServer.Init
    #[crate::probe::hit]
    pub fn init(bind: SocketAddr, version: &str) -> Result<Self, String> {
        ensure_steam_api_dll()?;
        let app = RUST_APP_ID.to_string();
        // SAFETY: main calls this before the server spawns its threads; nothing else touches the
        // environment concurrently.
        unsafe {
            std::env::set_var("SteamAppId", &app);
            std::env::set_var("SteamGameId", &app);
        }
        let ip = match bind.ip() {
            IpAddr::V4(v4) => v4,
            IpAddr::V6(_) => Ipv4Addr::UNSPECIFIED,
        };
        let (server, _client) = Server::init(
            ip,
            bind.port(),
            QUERY_PORT_SHARED,
            ServerMode::Authentication,
            version,
        )
        .map_err(|e| {
            format!(
                "Steam game server init failed: {e}. Steam must be installed and running (or \
                 steamclient64.dll beside rsf-server.exe); `+rsf.auth dev` skips Steam"
            )
        })?;
        server.set_dedicated_server(true);
        server.set_advertise_server_active(false);
        server.set_product(&app);
        server.set_mod_dir("rust");
        server.set_game_description("Rust");
        server.log_on_anonymous();
        tracing::info!("auth: steam (game server {ip}:{}, anonymous logon, not advertised)", bind.port());
        Ok(Self { server })
    }
}

impl Auth for SteamAuth {
    fn begin_session(&mut self, steamid: u64, ticket: &[u8]) -> bool {
        match self
            .server
            .begin_authentication_session(SteamId::from_raw(steamid), ticket)
        {
            Ok(()) => true,
            Err(e) => {
                tracing::info!("BeginAuthSession {steamid}: {e}");
                false
            }
        }
    }

    fn end_session(&mut self, steamid: u64) {
        self.server
            .end_authentication_session(SteamId::from_raw(steamid));
    }

    fn update_user(&mut self, steamid: u64, name: &str) {
        let Ok(name) = CString::new(name) else {
            return;
        };
        // SAFETY: the game-server interface lives as long as `self.server` (Steam is up); `name`
        // is NUL-terminated and outlives the call.
        unsafe {
            let gs = sys::SteamAPI_SteamGameServer_v015();
            if !gs.is_null() {
                sys::SteamAPI_ISteamGameServer_BUpdateUserData(gs, steamid, name.as_ptr(), 0);
            }
        }
    }

    fn poll(&mut self) -> Vec<TicketResponse> {
        let mut out = Vec::new();
        self.server.process_callbacks(|cb| match cb {
            CallbackResult::ValidateAuthTicketResponse(v) => {
                tracing::info!(
                    "Steam ValidateAuthTicketResponse {} (owner {}): {:?}",
                    v.steam_id.raw(),
                    v.owner_steam_id.raw(),
                    v.response
                );
                out.push(TicketResponse {
                    steamid: v.steam_id.raw(),
                    owner: v.owner_steam_id.raw(),
                    response: remap(&v.response),
                });
            }
            CallbackResult::SteamServersConnected(_) => tracing::info!("SteamServer Connected"),
            CallbackResult::SteamServerConnectFailure(f) => {
                tracing::warn!("SteamServer Connection Failure ({f:?})")
            }
            CallbackResult::SteamServersDisconnected(d) => {
                tracing::warn!("SteamServer Disconnected ({d:?})")
            }
            _ => {}
        });
        out
    }
}

/// port: SteamPlatform.RemapAuthResponse
#[crate::probe::hit]
fn remap(r: &Result<(), E>) -> AuthResponse {
    match r {
        Ok(()) => AuthResponse::Ok,
        Err(E::VACBanned) => AuthResponse::VacBanned,
        Err(E::PublisherIssuedBan) => AuthResponse::PublisherBanned,
        Err(E::VACCheckTimedOut) => AuthResponse::TimedOut,
        Err(E::AuthTicketCancelled) => AuthResponse::AuthTicketCanceled,
        Err(E::AuthTicketInvalidAlreadyUsed) => AuthResponse::AuthTicketAlreadyUsed,
        Err(E::AuthTicketInvalid) => AuthResponse::InvalidAuthSession,
        Err(E::AuthTicketNetworkIdentityFailure) => AuthResponse::NetworkIdentityFailure,
        Err(_) => AuthResponse::Invalid,
    }
}

#[cfg(windows)]
fn ensure_steam_api_dll() -> Result<(), String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut core::ffi::c_void;
    }
    let name: Vec<u16> = "steam_api64.dll\0".encode_utf16().collect();
    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call. The module stays
    // loaded for the process lifetime; the delay-load stubs then bind to it by name.
    let module = unsafe { LoadLibraryW(name.as_ptr()) };
    if module.is_null() {
        return Err("steam_api64.dll not found beside rsf-server.exe or on PATH: `cargo run -p \
                    rsf-server` puts steamworks-sys's copy on PATH, else copy \
                    <target>/<profile>/build/steamworks-sys-*/out/steam_api64.dll beside the exe \
                    (or run with `+rsf.auth dev`)"
            .into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn ensure_steam_api_dll() -> Result<(), String> {
    Ok(())
}
