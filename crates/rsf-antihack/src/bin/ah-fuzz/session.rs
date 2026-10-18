//! One connection to local vanilla built from rsf-client's public pieces (its `Client` keeps the
//! tick loop private): join, wake, then caller-built ticks with each ForcePosition obeyed.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use rsf_client::conn::{Connection, Inbound};
use rsf_client::join::{Handshake, JoinOptions, Phase};
use rsf_client::rpc::ServerRpc;
use rsf_client::world::player_flags;
use rsf_client::{Auth, EntityCache};
use rsf_net::{Direction, Packet, Payload, TickStream, Vector3};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};
use rsf_raknet::{Priority, Reliability};
use tokio::time::{interval, sleep_until};
use tracing::{info, warn};

use crate::log::ClientLog;

pub const TICK: Duration = Duration::from_micros(31_250);
const RELIABLE: Reliability = Reliability::ReliableOrdered;
/// `BUTTON.JUMP`.
pub const JUMP: i32 = 0x20;

/// What one tick says about the player.
#[derive(Clone, Copy, Debug)]
pub struct Input {
    pub pos: rsf_physics::Vec3,
    pub yaw: f32,
    pub flags: i32,
    pub ducking: f32,
    pub buttons: i32,
}

pub struct Session {
    conn: Connection,
    auth: Box<dyn Auth>,
    hs: Handshake,
    pub cache: EntityCache,
    stream: TickStream,
    pub seq: i64,
    last: Instant,
    /// Set by a ForcePosition RPC; the planner moves the player there.
    pub forced: Option<rsf_physics::Vec3>,
    pub kicked: Option<String>,
    pub log: ClientLog,
}

pub type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Session {
    pub async fn join(server: SocketAddr, mut auth: Box<dyn Auth>, log: ClientLog) -> Res<Session> {
        let creds = auth.begin().map_err(err)?;
        let conn = Connection::open(server, Duration::from_secs(10))
            .await
            .map_err(err)?;
        let mut s = Session {
            conn,
            auth,
            cache: EntityCache::new(creds.userid),
            hs: Handshake::new(creds, JoinOptions::default()),
            stream: TickStream::default(),
            seq: 0,
            last: Instant::now(),
            forced: None,
            kicked: None,
            log,
        };
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut pump = interval(Duration::from_millis(250));
        while s.hs.phase != Phase::InGame {
            tokio::select! {
                inbound = s.conn.recv() => s.on_inbound(inbound)?,
                _ = pump.tick() => s.auth.pump(),
                _ = sleep_until(deadline.into()) => return Err("join timed out".into()),
            }
            if let Some(k) = &s.kicked {
                return Err(format!("kicked while joining: {k}"));
            }
        }
        let own = s
            .cache
            .own_player()
            .ok_or("no own player after FinishLoading")?;
        info!(id = own.id, pos = ?own.pos, "spawned");
        s.log.own(own.id);
        Ok(s)
    }

    pub fn own_pos(&self) -> Option<rsf_physics::Vec3> {
        self.cache
            .own_player()
            .map(|e| rsf_physics::v3(e.pos.x, e.pos.y, e.pos.z))
    }

    fn own_flags(&self) -> i32 {
        self.cache
            .own_player()
            .and_then(|e| e.player.as_ref())
            .map_or(0, |p| p.flags)
    }

    pub fn sleeping(&self) -> bool {
        self.own_flags() & player_flags::SLEEPING != 0
    }

    fn on_inbound(&mut self, inbound: Inbound) -> Res<()> {
        let raw = match inbound {
            Inbound::Packet(b) => b,
            Inbound::Closed(r) => {
                self.kicked.get_or_insert(format!("closed: {r:?}"));
                return Ok(());
            }
        };
        let Ok(packet) = Packet::decode(Direction::ServerToClient, &raw) else {
            return Ok(());
        };
        if let Packet::DisconnectReason(r) = &packet {
            warn!(reason = %r.0, "disconnected by server");
            self.log.kick(&r.0);
            self.kicked = Some(r.0.clone());
            return Ok(());
        }
        for out in self.hs.on_packet(&packet).map_err(err)? {
            self.conn
                .send_raw(out, RELIABLE, Priority::Normal)
                .map_err(err)?;
        }
        if self.cache.apply(&packet) {
            return Ok(());
        }
        if let Packet::RpcMessage(m) = &packet {
            match ServerRpc::parse(m) {
                Ok(ServerRpc::FinishLoading) => self.hs.finished_loading(),
                Ok(ServerRpc::ForcePosition { pos, .. }) => {
                    let p = rsf_physics::v3(pos.x, pos.y, pos.z);
                    self.log.force(self.seq, p);
                    self.forced = Some(p);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Sends one tick, then handles traffic until the next tick is due.
    pub async fn tick(&mut self, input: Input) -> Res<()> {
        let dt = self.last.elapsed();
        self.last = Instant::now();
        self.seq += 1;
        let r = input.yaw.to_radians();
        let v = |p: rsf_physics::Vec3| Vector3 {
            x: p.x,
            y: p.y,
            z: p.z,
        };
        let tick = PlayerTick {
            input_state: Some(Box::new(InputMessage {
                buttons: input.buttons,
                aim_angles: Vector3 {
                    x: 0.0,
                    y: input.yaw,
                    z: 0.0,
                },
                // z carries our tick number to the server-side tap (unused on foot).
                mouse_delta: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: self.seq as f32,
                },
            })),
            position: v(input.pos),
            model_state: Some(Box::new(ModelState {
                look_dir: Vector3 {
                    x: r.sin(),
                    y: 0.0,
                    z: r.cos(),
                },
                flags: input.flags,
                ducking: input.ducking,
                ..ModelState::default()
            })),
            eye_pos: v(input.pos + rsf_physics::Vec3::UP * rsf_antihack::EYE_HEIGHT),
            delta_ms: dt.as_millis().min(u128::from(u32::MAX)) as u32,
            ..PlayerTick::default()
        };
        let packet = self.stream.encode(&tick).map_err(err)?;
        self.conn
            .send_raw(packet, RELIABLE, Priority::Normal)
            .map_err(err)?;
        self.auth.pump();
        let due = self.last + TICK;
        loop {
            tokio::select! {
                inbound = self.conn.recv() => self.on_inbound(inbound)?,
                _ = sleep_until(due.into()) => return Ok(()),
            }
            if self.kicked.is_some() {
                return Ok(());
            }
        }
    }

    pub async fn disconnect(mut self) -> Res<()> {
        let bye = rsf_net::DisconnectReason("Disconnected".into())
            .encode()
            .map_err(err)?;
        self.conn
            .send_raw(bye, Reliability::Reliable, Priority::Immediate)
            .map_err(err)?;
        let until = Instant::now() + Duration::from_millis(500);
        loop {
            tokio::select! {
                inbound = self.conn.recv() => if matches!(inbound, Inbound::Closed(_)) { break },
                _ = sleep_until(until.into()) => break,
            }
        }
        self.auth.end();
        self.conn.close().await.map_err(err)
    }
}
