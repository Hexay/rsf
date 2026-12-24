//! Drives a [`Sim`] with explicit time and decoded packets; decodes what it sends back.

use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use rsf_net::{Direction, GiveUserInformation, PROTOCOL, Packet, Payload, Ready, TickStream};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};
use rsf_proto::generated::protobuf::ClientReady;

use crate::Sim;
use crate::config::ServerConfig;
use crate::conn::auth::DevAuth;
use crate::entity::player::Player;
use crate::math::Vec3;
use crate::net::{ConnId, NetCommand, NetEvent};
use crate::sim::Content;
use crate::testing::{synthetic_map, synthetic_truth};
use crate::world::map::from_bytes;

pub const SEED: u32 = 4242;
pub const SIZE: u32 = 1000;
/// At least one Network run (its period is 62.5 ms at `player.tickrate_sv` 16).
pub const NET: Duration = Duration::from_millis(100);
/// The first player's net id: `net_global` (GlobalNetworkHandler) takes 1025 at startup.
pub const A_ID: u64 = 1026;
/// The second player: after A, its three containers, then rock and torch (item, held entity).
pub const B_ID: u64 = A_ID + 8;
/// Userid base of real (non-bot) clients: an id under 10 000 000 is a bot (`IsBot`), which every
/// server `Command` makes IsAdmin/IsDeveloper (`BotCommand`). Fixtures join bot ids (7, 8, …);
/// a test whose outcome depends on not being admin calls [`steam_clients`] first.
pub const STEAM: u64 = 76_561_198_000_000_000;

thread_local! {
    static CLIENT_BASE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// [`Harness::join`] on this test's thread adds [`STEAM`] to every userid.
pub fn steam_clients() {
    CLIENT_BASE.with(|b| b.set(STEAM));
}

/// The userid [`Harness::join`] gives `userid` on this thread.
pub fn client(userid: u64) -> u64 {
    CLIENT_BASE.with(std::cell::Cell::get) + userid
}

pub struct Harness {
    pub sim: Sim,
    pub now: Duration,
    /// Clients that ticked once keep ticking, as live ones do: a step finds none over 0.8 s silent (`player_stall`).
    pub ticking: bool,
}

impl Harness {
    pub fn from_sim(sim: Sim) -> Self {
        Self { sim, now: Duration::from_millis(1), ticking: true }
    }

    pub fn new() -> Self {
        Self::with(|_| {})
    }

    pub fn with(f: impl FnOnce(&mut ServerConfig)) -> Self {
        let content = Content {
            truth: synthetic_truth(),
            ..Default::default()
        };
        Self::with_content(f, content)
    }

    pub fn with_content(f: impl FnOnce(&mut ServerConfig), content: Content) -> Self {
        Self::with_auth(f, content, Box::new(DevAuth::default()))
    }

    pub fn with_auth(
        f: impl FnOnce(&mut ServerConfig),
        content: Content,
        auth: Box<dyn crate::conn::auth::Auth>,
    ) -> Self {
        Self::on_map(f, content, auth, from_bytes(&synthetic_map(SIZE, -20.0, 30.0), SEED).unwrap())
    }

    /// Boots on `map` instead of the synthetic one.
    pub fn on_map(
        f: impl FnOnce(&mut ServerConfig),
        content: Content,
        auth: Box<dyn crate::conn::auth::Auth>,
        map: crate::world::WorldInfo,
    ) -> Self {
        let mut cfg = ServerConfig::new("synthetic.map");
        f(&mut cfg);
        let mut content = content;
        let mut physics = content.physics.take().unwrap_or_else(crate::physics::Physics::empty);
        if physics.world_models.prefab_count() == 0 {
            physics.world_models = std::sync::Arc::new(crate::testing::synthetic_world_models());
        }
        content.physics = Some(physics);
        let mut sim = Sim::new(cfg, map, auth, content);
        // The first Network/Housekeeping runs are due at 0: get them out of the way.
        sim.step(Duration::ZERO, Vec::new());
        Self::from_sim(sim)
    }

    /// One loop at the current time.
    pub fn step(&mut self, events: Vec<NetEvent>) -> Vec<NetCommand> {
        if self.ticking {
            let now = self.now.as_secs_f32();
            let w = self.sim.world_mut();
            for mut p in w.query::<&mut Player>().iter_mut(w) {
                if p.last_tick_time.is_some_and(|t| now - t > 0.8) {
                    p.last_tick_time = Some(now);
                }
            }
        }
        self.sim.step(self.now, events)
    }

    /// Advance the clock, then one loop with no input.
    pub fn advance(&mut self, dt: Duration) -> Vec<NetCommand> {
        self.now += dt;
        self.step(Vec::new())
    }

    /// Three Network runs: every player has had its own update (`entity::admission`, every
    /// second run), so every queued `SendNetworkUpdate` went out.
    pub fn advance_updates(&mut self) -> Vec<NetCommand> {
        (0..3).flat_map(|_| self.advance(NET)).collect()
    }

    pub fn connect(&mut self, conn: u64) -> Vec<NetCommand> {
        let addr: SocketAddr = format!("127.0.0.{}:{}", 1 + conn % 200, 40000 + conn)
            .parse()
            .unwrap();
        self.step(vec![NetEvent::Connected {
            conn: ConnId(conn),
            addr,
        }])
    }

    pub fn send(&mut self, conn: u64, packet: Vec<u8>) -> Vec<NetCommand> {
        self.step(vec![NetEvent::Message {
            conn: ConnId(conn),
            data: Bytes::from(packet),
        }])
    }

    /// The frames `AuthorisationRoutine` takes after Steam's verdict, through Approved
    /// (`conn::auth::routine::advance`).
    pub fn auth_routine(&mut self) -> Vec<NetCommand> {
        (0..5).flat_map(|_| self.advance(Duration::from_millis(1))).collect()
    }

    /// GiveUserInformation, then the routine through Approved (or its reject).
    pub fn give_user_info(&mut self, conn: u64, info: GiveUserInformation) -> Vec<NetCommand> {
        let mut out = self.send(conn, info.encode().unwrap());
        out.extend(self.auth_routine());
        out
    }

    pub fn disconnect(&mut self, conn: u64) -> Vec<NetCommand> {
        self.step(vec![NetEvent::Disconnected {
            conn: ConnId(conn),
            reason: "ClientClosed".into(),
        }])
    }

    /// A just-pressed JUMP wakes an entered sleeper (BasePlayer.OnReceiveTick); returns the
    /// connection's tick stream for further ticks.
    pub fn wake(&mut self, conn: u64, at: Vec3) -> (TickStream, Vec<NetCommand>) {
        let mut s = TickStream::default();
        let jump = crate::entity::player::buttons::JUMP;
        let out = self.send(conn, tick_with(&mut s, at, Vec3::ZERO, jump));
        (s, out)
    }

    /// Connect → GiveUserInformation → Ready → the next Network run: everything sent.
    pub fn join(&mut self, conn: u64, userid: u64) -> Vec<NetCommand> {
        let mut out = self.connect(conn);
        out.extend(self.give_user_info(conn, user_info(client(userid))));
        out.extend(self.send(conn, ready()));
        out.extend(self.advance(NET));
        out
    }
}

pub fn user_info(userid: u64) -> GiveUserInformation {
    GiveUserInformation {
        userid,
        protocol: PROTOCOL,
        os: "windows".into(),
        username: format!("player{userid}"),
        // ConnectionAuth.OnNewConnection's minimum.
        token: vec![7; 32],
        language: "en".into(),
        ..Default::default()
    }
}

pub fn ready() -> Vec<u8> {
    let ready = ClientReady {
        global_networking: true,
        ..Default::default()
    };
    Ready(ready).encode().unwrap()
}

/// A tick that carries `pos` and view angles (and so moves an awake player).
pub fn tick(stream: &mut TickStream, pos: Vec3, aim: Vec3) -> Vec<u8> {
    tick_with(stream, pos, aim, 0)
}

/// [`tick`] with input buttons.
pub fn tick_with(stream: &mut TickStream, pos: Vec3, aim: Vec3, buttons: i32) -> Vec<u8> {
    tick_holding(stream, pos, aim, buttons, 0)
}

/// [`tick_with`] whose `activeItem` is `item`.
pub fn tick_holding(
    stream: &mut TickStream,
    pos: Vec3,
    aim: Vec3,
    buttons: i32,
    item: u64,
) -> Vec<u8> {
    let t = PlayerTick {
        active_item: rsf_proto::generated::global::ItemId(item),
        input_state: Some(Box::new(InputMessage {
            aim_angles: aim.proto(),
            buttons,
            ..Default::default()
        })),
        position: pos.proto(),
        model_state: Some(Box::new(ModelState::default())),
        eye_pos: pos.proto(),
        delta_ms: 100,
        ..Default::default()
    };
    stream.encode(&t).unwrap()
}

/// Server→client packets for `conn`, decoded, in send order.
pub fn packets(cmds: &[NetCommand], conn: u64) -> Vec<Packet> {
    cmds.iter()
        .filter_map(|c| match c {
            NetCommand::Send { conn: c, data, .. } if *c == ConnId(conn) => {
                Some(Packet::decode(Direction::ServerToClient, data).unwrap())
            }
            _ => None,
        })
        .collect()
}

pub fn closed(cmds: &[NetCommand], conn: u64) -> bool {
    cmds.iter()
        .any(|c| matches!(c, NetCommand::Close { conn: c } if *c == ConnId(conn)))
}

/// The DisconnectReason sent to `conn`, if any.
pub fn kicked(cmds: &[NetCommand], conn: u64) -> Option<String> {
    packets(cmds, conn).into_iter().find_map(|p| match p {
        Packet::DisconnectReason(r) => Some(r.0),
        _ => None,
    })
}

/// Short names for order assertions: `GroupEnter`, `Entities:<uid>`, `RPC:<name id>` ….
pub fn names(ps: &[Packet]) -> Vec<String> {
    ps.iter()
        .map(|p| match p {
            Packet::Entities(e) => format!(
                "Entities:{}",
                e.entity.base_networkable.as_ref().map_or(0, |b| b.uid.0)
            ),
            Packet::RpcMessage(r) => format!("RPC:{}", r.name_id),
            p => p.message_type().name().to_owned(),
        })
        .collect()
}
