//! Lockstep mode (`--fast`): the server's [`Sim`] in-process on a virtual clock, no RakNet. The
//! client's packets go in as `NetEvent`s at their due time, the sim is stepped through every
//! deadline in between, and its `NetCommand`s are the client's inbound packets, delivered with
//! zero latency. The capture and the log lines are stamped `epoch0 + sim time`, so the aligner
//! reads them as it reads a real-time run.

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
/// The capture's `conn` (vanilla's: the client's RakNet GUID).
const GUID: u64 = 1;
/// The real-time driver's wait between its DisconnectReason and closing the transport.
const BYE_GAP: Duration = Duration::from_millis(300);
/// One-way delay, each direction. Gotcha: with none, a reply is stamped at its request's send
/// time, and the capture's microsecond rounding can drop it out of every action window; real
/// time's (and vanilla's) delay also puts a reply after a send due in the same instant.
const LATENCY: Duration = Duration::from_millis(1);

struct Lockstep {
    sim: Sim,
    capture: Option<Capture>,
    /// Unix seconds at sim time 0.
    base: f64,
    /// Kept as a Duration: the sim's deadlines are, and a float round trip can land short of one.
    now: Duration,
    connected: bool,
}

impl Lockstep {
    fn secs(&self) -> f64 {
        self.now.as_secs_f64()
    }

    fn unix(&self) -> f64 {
        self.base + self.secs()
    }

    /// Steps at `now` with `events`; returns what the server sent the client and whether it
    /// closed the connection.
    fn step(&mut self, sink: &LogSink, events: Vec<NetEvent>) -> (Vec<Bytes>, bool) {
        let t = self.unix();
        sink.set_clock(Some(t));
        for ev in &events {
            match ev {
                NetEvent::Message { data, .. } => self.record(t, "in", data),
                NetEvent::Disconnected { .. } => self.connected = false,
                NetEvent::Connected { .. } => {}
            }
        }
        let out = self.sim.step(self.now, events);
        self.deliver(t, out)
    }

    fn deliver(&mut self, t: f64, out: Vec<NetCommand>) -> (Vec<Bytes>, bool) {
        let mut sent = Vec::new();
        let mut closed = false;
        for cmd in out {
            match cmd {
                NetCommand::Send { conn: CONN, data, .. } if self.connected => {
                    self.record(t, "out", &data);
                    sent.push(data);
                }
                NetCommand::Close { conn: CONN } if self.connected => {
                    self.connected = false;
                    closed = true;
                }
                _ => {}
            }
        }
        (sent, closed)
    }

    fn record(&mut self, t: f64, dir: &str, data: &[u8]) {
        if let Some(c) = &mut self.capture {
            c.record_at(t, GUID, dir, data);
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
    let (map, content, combat) = rsf_server::runtime::load_world(&cfg).map_err(|e| format!("server: {e}"))?;
    let capture = match &cfg.capture {
        Some(p) => Some(Capture::create(p).map_err(|e| format!("{}: {e}", p.display()))?),
        None => None,
    };
    let mut sim = Sim::new(cfg, map, Box::new(DevAuth::default()), content);
    sim.world_mut().insert_resource(combat);
    let base = sim.world().resource::<rsf_server::persist::Persist>().epoch0;
    let mut ls = Lockstep { sim, capture, base, now: Duration::ZERO, connected: true };
    let r = drive(&mut ls, plan, life, until, names, injects, sink);
    sink.set_clock(None);
    r
}

/// Packets on their way to the server, delivered in send order.
#[derive(Default)]
struct InFlight(Vec<(Duration, NetEvent)>);

impl InFlight {
    fn push(&mut self, at: Duration, ev: NetEvent) {
        let i = self.0.partition_point(|(t, _)| *t <= at);
        self.0.insert(i, (at, ev));
    }

    fn next(&self) -> Option<Duration> {
        self.0.first().map(|(t, _)| *t)
    }

    fn take_until(&mut self, now: Duration) -> Vec<NetEvent> {
        let n = self.0.partition_point(|(t, _)| *t <= now);
        self.0.drain(..n).map(|(_, ev)| ev).collect()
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
        for b in inbound {
            if let Some(reply) = c.on_packet(&b, arrive.as_secs_f64())? {
                wire.push(arrive + LATENCY, msg(reply));
            }
        }
        if closed {
            c.out.kicked.get_or_insert("transport closed: by server".into());
        }
        if c.out.kicked.is_some() {
            break;
        }
    }
    if ls.connected {
        let bye = DisconnectReason("Disconnected".into()).encode().map_err(|e| e.to_string())?;
        ls.now += LATENCY;
        ls.step(sink, vec![msg(bye)]);
        ls.now += BYE_GAP;
        ls.step(sink, vec![NetEvent::Disconnected { conn: CONN, reason: "Disconnected".into() }]);
    }
    let t = ls.unix();
    sink.set_clock(Some(t));
    let out = ls.sim.shutdown(ls.now, Vec::new());
    ls.deliver(t, out);
    if let Some(cap) = &mut ls.capture {
        cap.flush();
    }
    Ok(c.finish())
}
