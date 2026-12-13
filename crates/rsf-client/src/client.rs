//! One connection: join (handshake + snapshot), scripted movement, graceful disconnect.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use rsf_net::{DisconnectReason, Packet, Payload, Vector3};
use rsf_proto::generated::protobuf::Approval;
use rsf_raknet::{Priority, Reliability};
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::{MissedTickBehavior, interval, sleep_until};
use tracing::{info, warn};

use crate::auth::Auth;
use crate::conn::{Connection, Inbound};
use crate::dispatch::RELIABLE;
use crate::error::{ClientError, Result};
use crate::action::Pending;
use crate::join::{Handshake, JoinOptions, Phase};
use crate::movement::{Mover, TICK_INTERVAL, WALK_SPEED, buttons};
use crate::state::PlayerState;
use crate::world::{EntityCache, player_flags};

#[derive(Debug, Clone)]
pub struct ClientOptions {
    pub join: JoinOptions,
    pub connect_timeout: Duration,
    /// GiveUserInformation → FinishLoading, Steam auth and queue included.
    pub join_timeout: Duration,
    pub world_timeout: Duration,
    /// Receives a copy of every decoded server packet, join included (rsf-game's entity feed).
    pub packet_tap: Option<UnboundedSender<Packet>>,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            join: JoinOptions::default(),
            connect_timeout: Duration::from_secs(10),
            join_timeout: Duration::from_secs(120),
            world_timeout: Duration::from_secs(20),
            packet_tap: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub approval: Option<Approval>,
    pub own_id: u64,
    pub spawn: Option<Vector3>,
    /// Our position in the server's latest snapshot of us.
    pub server_pos: Option<Vector3>,
    /// Where our ticks last put us.
    pub client_pos: Option<Vector3>,
    pub ticks: u64,
    pub corrections: u64,
    pub entities: usize,
    pub received: BTreeMap<String, u64>,
    pub undecodable: BTreeMap<u8, u64>,
    /// `note.inv` toasts received: (itemid, amount), in order.
    pub notes: Vec<(i32, i32)>,
}

pub struct Client {
    pub(crate) conn: Connection,
    pub(crate) auth: Box<dyn Auth>,
    pub(crate) handshake: Handshake,
    pub cache: EntityCache,
    pub(crate) mover: Option<Mover>,
    pub(crate) facing: Option<Vector3>,
    pub(crate) own_flags: Option<i32>,
    pub(crate) report: Report,
    pub(crate) state: PlayerState,
    pub(crate) session: crate::msg::Session,
    pub(crate) pending: Pending,
    pub(crate) trees_requested: bool,
    pub(crate) packet_tap: Option<UnboundedSender<Packet>>,
}

impl Client {
    /// Connects to a loopback server and runs the handshake until RPC FinishLoading.
    pub async fn join(
        server: SocketAddr,
        mut auth: Box<dyn Auth>,
        opts: ClientOptions,
    ) -> Result<Self> {
        let creds = auth.begin()?;
        info!(auth = auth.kind(), ?creds, "credentials ready");
        let conn = Connection::open(server, opts.connect_timeout).await?;
        let mut c = Self {
            conn,
            auth,
            cache: EntityCache::new(creds.userid),
            handshake: Handshake::new(creds, opts.join.clone()),
            mover: None,
            facing: None,
            own_flags: None,
            report: Report::default(),
            state: PlayerState::default(),
            session: crate::msg::Session::default(),
            pending: Pending::default(),
            trees_requested: false,
            packet_tap: opts.packet_tap.clone(),
        };
        let started = Instant::now();
        let deadline = started + opts.join_timeout;
        let mut world_since: Option<Instant> = None;
        let mut housekeeping = interval(Duration::from_millis(250));
        while c.handshake.phase != Phase::InGame {
            tokio::select! {
                inbound = c.conn.recv() => c.on_inbound(inbound)?,
                _ = housekeeping.tick() => {
                    c.auth.pump();
                    if c.handshake.phase == Phase::LoadingWorld {
                        let since = *world_since.get_or_insert_with(Instant::now);
                        if since.elapsed() > opts.world_timeout {
                            for out in c.handshake.world_timed_out()? {
                                c.conn.send_raw(out, RELIABLE, Priority::Normal)?;
                            }
                        }
                    }
                }
                _ = sleep_until(deadline.into()) => return Err(ClientError::Timeout("FinishLoading")),
            }
        }
        c.report.approval = c.handshake.approval.clone();
        let own = c.cache.own_player().ok_or_else(|| {
            ClientError::Protocol("FinishLoading before our player's snapshot".into())
        })?;
        let mut mover = Mover::new(own.pos.clone(), 0.0);
        if let Some(dir) = c.facing.clone() {
            mover.face(dir);
        }
        info!(id = own.id, pos = ?own.pos, yaw = mover.yaw, took = ?started.elapsed(), "spawned");
        c.report.own_id = own.id;
        c.report.spawn = Some(own.pos.clone());
        c.mover = Some(mover);
        Ok(c)
    }

    fn on_inbound(&mut self, inbound: Inbound) -> Result<()> {
        match inbound {
            Inbound::Packet(b) => self.handle(&b),
            Inbound::Closed(r) => Err(ClientError::Transport(format!("closed: {r:?}"))),
        }
    }

    pub fn own_sleeping(&self) -> bool {
        self.cache
            .own_player()
            .and_then(|e| e.player.as_ref())
            .is_some_and(|p| p.flags & player_flags::SLEEPING != 0)
    }

    /// Sends ticks every [`TICK_INTERVAL`] while handling inbound traffic; `input` picks each
    /// tick's buttons and movement and returns `None` to stop. Pending actions ride the tick.
    pub(crate) async fn drive(
        &mut self,
        mut input: impl FnMut(&mut Self, u64) -> Option<(i32, f32)>,
    ) -> Result<()> {
        let mut ticker = interval(TICK_INTERVAL);
        ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut last = Instant::now();
        let mut n = 0u64;
        loop {
            tokio::select! {
                inbound = self.conn.recv() => self.on_inbound(inbound)?,
                _ = ticker.tick() => {
                    let Some((buttons, metres)) = input(self, n) else { return Ok(()) };
                    n += 1;
                    let dt = last.elapsed();
                    last = Instant::now();
                    let buttons = self.pending.tick_buttons(buttons);
                    let mover = self.mover.as_mut().ok_or(ClientError::Protocol("not spawned".into()))?;
                    mover.step(metres);
                    let packet = mover.tick(buttons, dt)?;
                    self.conn.send_raw(packet, RELIABLE, Priority::Normal)?;
                    for after in self.pending.take_after_tick() {
                        self.conn.send_raw(after, RELIABLE, Priority::Normal)?;
                    }
                    self.auth.pump();
                }
            }
        }
    }

    /// Wakes a sleeping spawn: `EndSleeping` runs on a just-pressed JUMP (BasePlayer.cs:15288-15296).
    pub async fn wake(&mut self, timeout: Duration) -> Result<()> {
        if !self.own_sleeping() {
            return Ok(());
        }
        let ticks = timeout.as_millis() as u64 / TICK_INTERVAL.as_millis() as u64;
        self.drive(|c, n| {
            if n > 2 && !c.own_sleeping() {
                return None;
            }
            (n < ticks).then_some((if n == 1 { buttons::JUMP } else { 0 }, 0.0))
        })
        .await?;
        if self.own_sleeping() {
            warn!("still sleeping after {timeout:?}");
        } else {
            info!("woke up");
        }
        Ok(())
    }

    /// Walks until `metres` from the start along the facing direction at [`WALK_SPEED`]. With no
    /// terrain model the height is held, so a slope trips antihack: on each server correction
    /// (we are snapped back) turn 90° and carry on, giving up after four headings.
    pub async fn walk(&mut self, metres: f32) -> Result<()> {
        let per_tick = WALK_SPEED * TICK_INTERVAL.as_secs_f32();
        let max_ticks = 4 * (metres / per_tick).ceil().max(0.0) as u64 + 40;
        let from = self
            .mover
            .as_ref()
            .ok_or(ClientError::Protocol("not spawned".into()))?
            .pos
            .clone();
        info!(metres, ?from, "walking");
        let mut seen = self.report.corrections;
        let mut turns = 0;
        self.drive(|c, n| {
            let m = c.mover.as_mut()?;
            if c.report.corrections != seen {
                seen = c.report.corrections;
                turns += 1;
                m.yaw = (m.yaw + 90.0) % 360.0;
                warn!(yaw = m.yaw, "blocked; turning");
            }
            let done = horizontal_distance(&from, &m.pos) >= metres;
            (!done && turns < 4 && n < max_ticks).then_some((buttons::FORWARD, per_tick))
        })
        .await?;
        let to = self
            .mover
            .as_ref()
            .map(|m| m.pos.clone())
            .unwrap_or_default();
        let moved = horizontal_distance(&from, &to);
        info!(?to, moved, turns, "walk done");
        if moved + 1e-3 < metres {
            warn!(moved, metres, "walk fell short");
        }
        Ok(())
    }

    /// Keeps ticking in place, so the server sees us idle rather than stalled.
    pub async fn idle(&mut self, d: Duration) -> Result<()> {
        self.hold_buttons(0, d).await
    }

    /// Keeps ticking in place with `buttons` held (a mounted driver's input).
    pub async fn hold_buttons(&mut self, buttons: i32, d: Duration) -> Result<()> {
        let ticks = d.as_millis() as u64 / TICK_INTERVAL.as_millis() as u64;
        self.drive(|_, n| (n < ticks).then_some((buttons, 0.0))).await
    }

    /// The real client's `Disconnect("Disconnected", sendReasonToServer: true)`: DisconnectReason
    /// ReliableUnordered + Immediate, then the RakNet close (Facepunch.Raknet Client.cs:167-198).
    pub async fn disconnect(mut self) -> Result<Report> {
        let bye = DisconnectReason("Disconnected".into()).encode()?;
        self.conn
            .send_raw(bye, Reliability::Reliable, Priority::Immediate)?;
        // Let the reason be acked before the close notification races it.
        let until = Instant::now() + Duration::from_millis(500);
        loop {
            tokio::select! {
                inbound = self.conn.recv() => if let Inbound::Closed(r) = inbound {
                    info!(reason = ?r, "server closed after our DisconnectReason");
                    break;
                } else if let Inbound::Packet(b) = inbound {
                    _ = self.handle(&b);
                },
                _ = sleep_until(until.into()) => break,
            }
        }
        self.auth.end();
        let mut report = std::mem::take(&mut self.report);
        report.entities = self.cache.len();
        if let Some(m) = &self.mover {
            report.client_pos = Some(m.pos.clone());
            report.ticks = m.ticks_sent();
        }
        self.conn.close().await?;
        info!("disconnected");
        Ok(report)
    }
}

fn horizontal_distance(a: &Vector3, b: &Vector3) -> f32 {
    (a.x - b.x).hypot(a.z - b.z)
}
