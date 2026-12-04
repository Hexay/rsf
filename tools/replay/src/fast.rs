//! Lockstep mode (`--fast`): the server's [`Sim`] in-process on a virtual clock, no RakNet. The
//! client's packets go in as `NetEvent`s at their due time, the sim is stepped through every
//! deadline in between, and its `NetCommand`s are the client's inbound packets, delivered with
//! zero latency. The capture and the log lines are stamped `epoch0 + sim time`, so the aligner
//! reads them as it reads a real-time run.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use bytes::Bytes;
use capdiff::names::Names;
use rsf_net::{DisconnectReason, Payload};
use rsf_server::conn::auth::DevAuth;
use rsf_server::net::capture::Capture;
use rsf_server::net::{ConnId, NetCommand, NetEvent};
use rsf_server::{ServerConfig, Sim};

use crate::client::{Client, JOIN_TIMEOUT, LINGER, Outcome, queue};
use crate::inject::Inject;
use crate::plan::{Life, Plan};
use crate::server::LogSink;

const CONN: ConnId = ConnId(1);
/// The real-time driver's wait between its DisconnectReason and closing the transport.
pub const BYE_GAP: Duration = Duration::from_millis(300);
/// One-way delay, each direction. Gotcha: with none, a reply is stamped at its request's send
/// time, and the capture's microsecond rounding can drop it out of every action window; real
/// time's (and vanilla's) delay also puts a reply after a send due in the same instant.
pub const LATENCY: Duration = Duration::from_millis(1);
/// Unix seconds at sim time 0. Gotcha: the wall clock here made runs differ, since stamps are
/// rounded to microseconds at `EPOCH + t` and action windows cut on them.
pub const EPOCH: f64 = 1_800_000_000.0;

/// The sim and what its clients exchanged with it. A connection's capture `conn` is its id
/// (vanilla's: the client's RakNet GUID).
pub struct Lockstep {
    pub sim: Sim,
    capture: Option<Capture>,
    /// Unix seconds at sim time 0.
    pub base: f64,
    /// Kept as a Duration: the sim's deadlines are, and a float round trip can land short of one.
    pub now: Duration,
    open: HashSet<ConnId>,
}

/// What one step sent: each packet with its connection, and the connections the server closed.
pub type Sent = (Vec<(ConnId, Bytes)>, Vec<ConnId>);

impl Lockstep {
    /// The server for `cfg`, in-process at sim time 0, at a fixed epoch ([`EPOCH`]) unless
    /// `cfg` sets one.
    pub fn boot(mut cfg: ServerConfig) -> Result<Self, String> {
        cfg.epoch.get_or_insert(EPOCH);
        let (map, content, combat) = rsf_server::runtime::load_world(&cfg).map_err(|e| format!("server: {e}"))?;
        let capture = match &cfg.capture {
            Some(p) => Some(Capture::create(p).map_err(|e| format!("{}: {e}", p.display()))?),
            None => None,
        };
        let now = Duration::from_secs_f64(cfg.clock.time.max(0.0));
        let mut sim = Sim::new(cfg, map, Box::new(DevAuth::default()), content);
        rsf_server::runtime::install_world_data(&mut sim, combat);
        let base = sim.world().resource::<rsf_server::persist::Persist>().epoch0;
        Ok(Self { sim, capture, base, now, open: HashSet::new() })
    }

    fn secs(&self) -> f64 {
        self.now.as_secs_f64()
    }

    pub fn unix(&self) -> f64 {
        self.base + self.secs()
    }

    pub fn is_open(&self, c: ConnId) -> bool {
        self.open.contains(&c)
    }

    /// Steps at `now` with `events`.
    pub fn step(&mut self, sink: &LogSink, events: Vec<NetEvent>) -> Sent {
        let t = self.unix();
        sink.set_clock(Some(t));
        for ev in &events {
            match ev {
                NetEvent::Message { conn, data } => self.record(t, *conn, "in", data),
                NetEvent::Disconnected { conn, .. } => _ = self.open.remove(conn),
                NetEvent::Connected { conn, .. } => _ = self.open.insert(*conn),
            }
        }
        let out = self.sim.step(self.now, events);
        self.deliver(t, out)
    }

    fn deliver(&mut self, t: f64, out: Vec<NetCommand>) -> Sent {
        let mut sent = Vec::new();
        let mut closed = Vec::new();
        for cmd in out {
            match cmd {
                NetCommand::Send { conn, data, .. } if self.open.contains(&conn) => {
                    self.record(t, conn, "out", &data);
                    sent.push((conn, data));
                }
                NetCommand::Close { conn } if self.open.remove(&conn) => closed.push(conn),
                _ => {}
            }
        }
        (sent, closed)
    }

    fn record(&mut self, t: f64, conn: ConnId, dir: &str, data: &[u8]) {
        if let Some(c) = &mut self.capture {
            c.record_at(t, conn.0, dir, data);
        }
    }

    /// Says goodbye on `conn` at `now` (its DisconnectReason, then the transport closing).
    pub fn bye(&mut self, sink: &LogSink, conn: ConnId) -> Result<(), String> {
        let bye = DisconnectReason("Disconnected".into()).encode().map_err(|e| e.to_string())?;
        self.now += LATENCY;
        self.step(sink, vec![NetEvent::Message { conn, data: Bytes::from(bye) }]);
        self.now += BYE_GAP;
        self.step(sink, vec![NetEvent::Disconnected { conn, reason: "Disconnected".into() }]);
        Ok(())
    }

    /// Shuts the server down at `now` and flushes the capture.
    pub fn finish(&mut self, sink: &LogSink) {
        let t = self.unix();
        sink.set_clock(Some(t));
        let out = self.sim.shutdown(self.now, Vec::new());
        self.deliver(t, out);
        if let Some(cap) = &mut self.capture {
            cap.flush();
        }
    }
}

pub fn run(
    cfg: ServerConfig,
    plan: &Plan,
    life: &Life,
    until: Option<f64>,
    names: &Names,
    injects: &[Inject],
    sink: &LogSink,
) -> Result<Outcome, String> {
    sink.set_clock(Some(EPOCH));
    let mut ls = Lockstep::boot(cfg)?;
    ls.open.insert(CONN);
    let r = drive(&mut ls, plan, life, until, names, injects, sink);
    sink.set_clock(None);
    r
}

/// Packets on their way to the server, delivered in send order; a frame's ([`InFlight::take_frame`])
/// vanilla packets in vanilla's arrival order.
#[derive(Default)]
pub struct InFlight(Vec<(Duration, Option<f64>, NetEvent)>);

impl InFlight {
    pub fn push(&mut self, at: Duration, ev: NetEvent) {
        self.insert(at, None, ev);
    }

    /// A packet vanilla received at unix `vanilla`.
    pub fn push_vanilla(&mut self, at: Duration, vanilla: f64, ev: NetEvent) {
        self.insert(at, Some(vanilla), ev);
    }

    fn insert(&mut self, at: Duration, vanilla: Option<f64>, ev: NetEvent) {
        let i = self.0.partition_point(|(t, _, _)| *t <= at);
        self.0.insert(i, (at, vanilla, ev));
    }

    /// What arrives by `now` for one vanilla frame's step: its Net.sv.Cycle reads the vanilla
    /// packets in vanilla's arrival order, which ours' times can swap (a Ready lands on its frame's
    /// instant, ahead of packets vanilla received before it: deaths3-prevlives-s3's kick before
    /// a join's broadcast); other events keep their places.
    pub fn take_frame(&mut self, now: Duration) -> Vec<NetEvent> {
        let n = self.0.partition_point(|(t, _, _)| *t <= now);
        let mut taken: Vec<_> = self.0.drain(..n).map(|(_, v, ev)| (v, ev)).collect();
        let slots: Vec<usize> = taken.iter().enumerate().filter(|(_, (v, _))| v.is_some()).map(|(i, _)| i).collect();
        let mut keyed: Vec<(f64, NetEvent)> = slots.iter().rev().map(|&i| taken.remove(i)).map(|(v, ev)| (v.unwrap_or(f64::INFINITY), ev)).collect();
        keyed.reverse();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (&i, (v, ev)) in slots.iter().zip(keyed) {
            taken.insert(i, (Some(v), ev));
        }
        taken.into_iter().map(|(_, ev)| ev).collect()
    }

    pub fn next(&self) -> Option<Duration> {
        self.0.first().map(|(t, _, _)| *t)
    }

    /// When the first event for a connection `of` picks arrives.
    pub fn next_for(&self, of: impl Fn(ConnId) -> bool) -> Option<Duration> {
        self.0.iter().find(|(_, _, ev)| of(conn_of(ev))).map(|(t, _, _)| *t)
    }

    pub fn take_until(&mut self, now: Duration) -> Vec<NetEvent> {
        let n = self.0.partition_point(|(t, _, _)| *t <= now);
        self.0.drain(..n).map(|(_, _, ev)| ev).collect()
    }
}

fn conn_of(ev: &NetEvent) -> ConnId {
    match ev {
        NetEvent::Message { conn, .. } | NetEvent::Disconnected { conn, .. } | NetEvent::Connected { conn, .. } => *conn,
    }
}

fn drive(
    ls: &mut Lockstep,
    plan: &Plan,
    life: &Life,
    until: Option<f64>,
    names: &Names,
    injects: &[Inject],
    sink: &LogSink,
) -> Result<Outcome, String> {
    let mut c = Client::new(plan, names);
    let queue = queue(plan, life, until, injects);
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 50_000));
    let msg = |data: Vec<u8>| NetEvent::Message { conn: CONN, data: Bytes::from(data) };
    let secs = |s: f64| Duration::from_secs_f64(s.max(0.0));
    let mut wire = InFlight::default();
    wire.push(Duration::ZERO, NetEvent::Connected { conn: CONN, addr });
    let mut next = 0;
    let mut linger_until: Option<Duration> = None;
    loop {
        if next == queue.len() && linger_until.is_none() {
            linger_until = Some(ls.now + secs(LINGER));
        }
        let due = queue.get(next).and_then(|&(_, t, a)| c.due(t, a, life)).map(|d| secs(d).max(ls.now));
        let step_at = wire.next().unwrap_or(Duration::MAX).min(ls.sim.next_deadline()).max(ls.now);
        if let Some(d) = due.filter(|&d| d <= step_at) {
            ls.now = d;
            if let Some(raw) = c.bytes(queue[next].0, injects, ls.unix()) {
                wire.push(d + LATENCY, msg(raw));
            }
            next += 1;
            continue;
        }
        let end = match (due, linger_until) {
            (Some(_), _) => Duration::MAX,
            (None, Some(l)) => l,
            (None, None) => secs(JOIN_TIMEOUT),
        };
        if step_at > end {
            if linger_until.is_none() && c.fl_at.is_none() {
                return Err("no FinishLoading from our server".into());
            }
            break;
        }
        ls.now = step_at;
        let (inbound, closed) = ls.step(sink, wire.take_until(step_at));
        let arrive = step_at + LATENCY;
        for (_, b) in inbound {
            if let Some(reply) = c.on_packet(&b, arrive.as_secs_f64())? {
                wire.push(arrive + LATENCY, msg(reply));
            }
        }
        if !closed.is_empty() {
            c.out.kicked.get_or_insert("transport closed: by server".into());
        }
        if c.out.kicked.is_some() {
            break;
        }
    }
    if ls.is_open(CONN) {
        ls.bye(sink, CONN)?;
    }
    ls.finish(sink);
    Ok(c.finish())
}
