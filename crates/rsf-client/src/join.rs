//! The join handshake as a pure state machine (research/08 §3): RequestUserInformation →
//! GiveUserInformation → [QueueUpdate…] → Approved → [World request … Done] → Ready → snapshot →
//! RPC FinishLoading. Feed it server packets; it returns the packets to send.

use rsf_net::{
    Approved, GiveUserInformation, PROTOCOL, Packet, Payload, Ready, WorldData, WorldRequest,
};
use rsf_proto::generated::protobuf::{
    Approval, ClientReady, ClientReadyClientInfo, WorldMessageMessageType,
};
use tracing::{info, warn};

use crate::auth::Credentials;
use crate::error::{ClientError, Result};

/// What GiveUserInformation/Ready claim about the client. Defaults mirror a Windows client on the
/// release branch.
#[derive(Debug, Clone)]
pub struct JoinOptions {
    pub os: String,
    pub branch: String,
    pub language: String,
    /// Minimums from the live Facepunch manifest when the server fetched one (ConnectionAuth.cs:
    /// 122-130; an online staging server does). Defaults are `i32::MAX` so the gate always passes.
    pub client_changeset: i32,
    pub client_build_time: i64,
    /// Ask for the prefab/path lists when `Approval.levelTransfer` is set, as a real client may.
    pub request_world: bool,
    pub global_networking: bool,
    /// ClientReady's info sets `global.god` (`BasePlayer.IsGod` for an admin).
    pub god: bool,
}

impl Default for JoinOptions {
    fn default() -> Self {
        Self {
            os: "windows".into(),
            branch: String::new(),
            language: "en".into(),
            client_changeset: i32::MAX,
            client_build_time: i64::from(i32::MAX),
            request_world: true,
            // The real client's ClientReady leaves it false (out/tap/25675327-realclient).
            global_networking: false,
            god: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    AwaitingRequest,
    Authenticating,
    Queued {
        position: u16,
    },
    LoadingWorld,
    /// Ready sent; the server streams our snapshot until RPC FinishLoading.
    Spawning,
    InGame,
}

pub struct Handshake {
    pub phase: Phase,
    opts: JoinOptions,
    creds: Credentials,
    pub approval: Option<Approval>,
    pub world_prefabs: usize,
    pub world_paths: usize,
}

impl Handshake {
    pub fn new(creds: Credentials, opts: JoinOptions) -> Self {
        Self {
            phase: Phase::AwaitingRequest,
            opts,
            creds,
            approval: None,
            world_prefabs: 0,
            world_paths: 0,
        }
    }

    pub fn user_information(&self) -> GiveUserInformation {
        GiveUserInformation {
            userid: self.creds.userid,
            protocol: PROTOCOL,
            os: self.opts.os.clone(),
            username: self.creds.username.clone(),
            branch: self.opts.branch.clone(),
            token: self.creds.token.clone(),
            anticheat_id: String::new(),
            anticheat_token: String::new(),
            client_changeset: self.opts.client_changeset,
            client_build_time: self.opts.client_build_time,
            language: self.opts.language.clone(),
        }
    }

    pub fn ready(&self) -> Ready {
        let mut client_info = vec![ClientReadyClientInfo {
            name: Some("client.headless".into()),
            value: Some("rsf-client".into()),
        }];
        if self.opts.god {
            // `Connection.info.GetBool` is `bool.TryParse`: "1" reads false.
            client_info.push(ClientReadyClientInfo { name: Some("global.god".into()), value: Some("True".into()) });
        }
        Ready(ClientReady {
            client_info,
            global_networking: self.opts.global_networking,
            party: None,
        })
    }

    /// Advances on one server packet; returns encoded packets to send, in order.
    pub fn on_packet(&mut self, p: &Packet) -> Result<Vec<Vec<u8>>> {
        match (p, self.phase) {
            (Packet::RequestUserInformation(_), Phase::AwaitingRequest) => {
                self.phase = Phase::Authenticating;
                info!(
                    userid = self.creds.userid,
                    username = %self.creds.username,
                    token_len = self.creds.token.len(),
                    "RequestUserInformation -> GiveUserInformation (protocol {PROTOCOL})"
                );
                Ok(vec![self.user_information().encode()?])
            }
            (Packet::QueueUpdate(q), Phase::Authenticating | Phase::Queued { .. }) => {
                info!(queued = q.queued, position = q.position, "QueueUpdate");
                self.phase = Phase::Queued {
                    position: q.position,
                };
                Ok(vec![])
            }
            (Packet::Approved(a), Phase::Authenticating | Phase::Queued { .. }) => {
                self.on_approved(a)
            }
            (Packet::WorldData(w), Phase::LoadingWorld) => self.on_world(w),
            (Packet::RequestUserInformation(_) | Packet::Approved(_), phase) => Err(
                ClientError::Protocol(format!("{:?} in phase {phase:?}", p.message_type())),
            ),
            _ => Ok(vec![]),
        }
    }

    /// The server ignored or never answered the World request: go on without it.
    pub fn world_timed_out(&mut self) -> Result<Vec<Vec<u8>>> {
        warn!(
            prefabs = self.world_prefabs,
            "no World Done; sending Ready anyway"
        );
        self.send_ready()
    }

    pub fn finished_loading(&mut self) {
        self.phase = Phase::InGame;
    }

    fn on_approved(&mut self, a: &Approved) -> Result<Vec<Vec<u8>>> {
        let ap = &a.0;
        info!(
            level = ap.level.as_deref().unwrap_or(""),
            hostname = ap.hostname.as_deref().unwrap_or(""),
            seed = ap.level_seed,
            size = ap.level_size,
            checksum = ap.checksum.as_deref().unwrap_or(""),
            encryption = ap.encryption,
            transfer = ap.level_transfer,
            version = ap.version.as_deref().unwrap_or(""),
            "Approved"
        );
        if ap.encryption != 0 {
            // TODO: level 1 is Craptography XOR (research/08 §4); level 2 needs EAC.
            return Err(ClientError::Protocol(format!(
                "server encryption {} unsupported; run it with +server.encryption 0",
                ap.encryption
            )));
        }
        let transfer = ap.level_transfer;
        self.approval = Some(ap.clone());
        if self.opts.request_world && transfer {
            self.phase = Phase::LoadingWorld;
            info!("World request");
            return Ok(vec![WorldRequest(WorldRequest::REQUEST).encode()?]);
        }
        self.send_ready()
    }

    fn on_world(&mut self, w: &WorldData) -> Result<Vec<Vec<u8>>> {
        self.world_prefabs += w.0.prefabs.len();
        self.world_paths += w.0.paths.len();
        if w.0.status != WorldMessageMessageType::Done {
            return Ok(vec![]);
        }
        info!(
            prefabs = self.world_prefabs,
            paths = self.world_paths,
            "World Done"
        );
        self.send_ready()
    }

    fn send_ready(&mut self) -> Result<Vec<Vec<u8>>> {
        self.phase = Phase::Spawning;
        info!("Ready");
        Ok(vec![self.ready().encode()?])
    }
}

#[cfg(test)]
#[path = "tests/join.rs"]
mod tests;
