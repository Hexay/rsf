//! Session tickets from the logged-in Steam client (`ISteamUser::GetAuthSessionTicket`), which the
//! server feeds to `BeginAuthSession` (research/08 §3).

use std::sync::mpsc;
use std::time::{Duration, Instant};

use steamworks::networking_types::NetworkingIdentity;
use steamworks::{AuthSessionTicketResponse, AuthTicket, Client};

use super::{Auth, Credentials, RUST_APP_ID};
use crate::error::{ClientError, Result};

const TICKET_WAIT: Duration = Duration::from_secs(10);

pub struct SteamAuth {
    client: Client,
    ticket: Option<AuthTicket>,
}

impl SteamAuth {
    /// Attaches to the running Steam client as app 252490 (no steam_appid.txt needed).
    pub fn init() -> Result<Self> {
        ensure_steam_api_dll()?;
        let client = Client::init_app(RUST_APP_ID).map_err(|e| {
            ClientError::Auth(format!(
                "Steam init failed: {e}. Steam must be running and logged in with an account that owns Rust ({RUST_APP_ID})"
            ))
        })?;
        if !client.user().logged_on() {
            return Err(ClientError::Auth(
                "the Steam client is not connected to Steam (offline mode?)".into(),
            ));
        }
        Ok(Self {
            client,
            ticket: None,
        })
    }
}

impl Auth for SteamAuth {
    fn kind(&self) -> &'static str {
        "steam"
    }

    fn begin(&mut self) -> Result<Credentials> {
        self.end();
        let (tx, rx) = mpsc::channel();
        let _cb = self
            .client
            .register_callback(move |r: AuthSessionTicketResponse| _ = tx.send(r));
        let user = self.client.user();
        // No remote identity: the ticket is validated by a game server's BeginAuthSession.
        let (ticket, bytes) = user.authentication_session_ticket(NetworkingIdentity::new());
        self.ticket = Some(ticket);
        let deadline = Instant::now() + TICKET_WAIT;
        loop {
            self.client.run_callbacks();
            if let Some(r) = rx.try_iter().find(|r| r.ticket == ticket) {
                r.result
                    .map_err(|e| ClientError::Auth(format!("Steam refused a ticket: {e}")))?;
                break;
            }
            if Instant::now() >= deadline {
                return Err(ClientError::Timeout("GetAuthSessionTicketResponse"));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(Credentials {
            userid: user.steam_id().raw(),
            username: self.client.friends().name(),
            token: bytes,
        })
    }

    fn pump(&mut self) {
        self.client.run_callbacks();
    }

    fn end(&mut self) {
        if let Some(t) = self.ticket.take() {
            self.client.user().cancel_authentication_ticket(t);
        }
    }
}

impl Drop for SteamAuth {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(windows)]
fn ensure_steam_api_dll() -> Result<()> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut core::ffi::c_void;
    }
    let name: Vec<u16> = "steam_api64.dll\0".encode_utf16().collect();
    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call. The module stays
    // loaded for the process lifetime; the delay-load stubs then bind to it by name.
    let module = unsafe { LoadLibraryW(name.as_ptr()) };
    if module.is_null() {
        return Err(ClientError::Auth(
            "steam_api64.dll not found next to the binary or on PATH (`cargo run -p rsf-client` \
             puts steamworks-sys's copy on PATH; otherwise copy it beside rsf-client.exe)"
                .into(),
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn ensure_steam_api_dll() -> Result<()> {
    Ok(())
}
