//! Runs ops against one in-process [`Sim`] on a virtual clock (no RakNet), as tools/replay's
//! lockstep mode does: every step is caught for panics and timed, every server→client
//! DisconnectReason is noted as a kick.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use bytes::Bytes;
use rsf_net::{DisconnectReason, GiveUserInformation, MessageType, PROTOCOL, Payload, Ready, packet_type};
use rsf_proto::generated::protobuf::ClientReady;
use rsf_server::Sim;
use rsf_server::net::{ConnId, NetCommand, NetEvent};

use crate::allow::allowed;
use crate::case::{Op, unhex};
use crate::cputime::Stopwatch;
use crate::failure::{Failure, take_panic};
use crate::oracle;
use crate::probe;
use crate::world::World0;

/// Gap between consecutive packet ops.
const PACKET_GAP: Duration = Duration::from_millis(5);
/// Loading time between Ready and the wake tick, then 100 ms waits until the snapshot is through.
const LOAD: Duration = Duration::from_millis(500);
const LOAD_POLLS: usize = 100;
/// Responses gathered after a probe before it counts as accepted.
const PROBE_WAIT: Duration = Duration::from_millis(200);
const TIMER_SLACK: u128 = 5;
/// One step's outbound bytes past which the server is flooding.
const OUT_BYTES_LIMIT: usize = 64 << 20;

pub struct Limits {
    pub slow_ms: u128,
    /// Steps exempt from the slow oracle (at least the Sim's first second).
    pub warm_steps: u64,
}

pub struct Runner<'w> {
    w: &'w World0,
    pub sim: Sim,
    pub now: Duration,
    pub steps: u64,
    pub kicked: HashMap<u64, String>,
    /// Connections we dropped or the server closed.
    pub gone: HashSet<u64>,
    pub base: oracle::Baseline,
    /// Joins, and those that ended with the player awake (the junk's reach).
    pub joins: u64,
    pub awake: u64,
    limits: Limits,
    op_label: String,
}

impl<'w> Runner<'w> {
    pub fn new(w: &'w World0, limits: Limits) -> Result<Self, Failure> {
        let sim = catch_unwind(AssertUnwindSafe(|| w.sim())).map_err(|_| take_panic())?;
        let mut r = Self {
            w,
            sim,
            now: Duration::from_millis(1),
            steps: 0,
            kicked: HashMap::new(),
            gone: HashSet::new(),
            base: oracle::Baseline::default(),
            joins: 0,
            awake: 0,
            limits,
            op_label: "start".into(),
        };
        r.advance(Duration::from_secs(1))?;
        r.limits.warm_steps = r.limits.warm_steps.max(r.steps);
        r.base = oracle::Baseline::take(r.sim.world_mut());
        Ok(r)
    }

    pub fn exec(&mut self, op: &Op) -> Result<(), Failure> {
        self.op_label = label(op);
        match op {
            Op::Connect { conn } => self.connect(*conn),
            Op::Join { conn, userid } => self.join(*conn, *userid),
            Op::Send { conn, hex, .. } => {
                let data = unhex(hex).unwrap_or_default();
                self.send(*conn, vec![data])
            }
            Op::Flood { conn, hex, n, .. } => {
                let data = unhex(hex).unwrap_or_default();
                self.send(*conn, vec![data; *n as usize])
            }
            Op::Probe { conn } => self.probe(*conn),
            Op::Kill { conn, wounded } => {
                let (conn, wounded) = (*conn, *wounded);
                let w = self.sim.world_mut();
                catch_unwind(AssertUnwindSafe(|| probe::kill(w, conn, wounded))).map_err(|_| take_panic())?;
                self.advance(PACKET_GAP)
            }
            Op::Advance { ms } => self.advance(Duration::from_millis(*ms)),
            Op::Disconnect { conn } => {
                self.gone.insert(*conn);
                self.now += PACKET_GAP;
                self.step(vec![NetEvent::Disconnected { conn: ConnId(*conn), reason: "ClientClosed".into() }])
            }
            Op::SaveLoad => self.save_load(),
        }
        .or_else(|f| if matches!(f, Failure::KickOnValid { .. }) && allowed(&f.signature()) { Ok(()) } else { Err(f) })?;
        match oracle::check(self.sim.world_mut(), &self.base).into_iter().find(|f| !allowed(&f.signature())) {
            Some(f) => Err(f),
            None => Ok(()),
        }
    }

    /// What the junk left behind must save, read back and load (`persist`).
    fn save_load(&mut self) -> Result<(), Failure> {
        let world = self.sim.world();
        let (bytes, _) =
            catch_unwind(AssertUnwindSafe(|| rsf_server::persist::write::to_bytes(world))).map_err(|_| take_panic())?;
        let sav = rsf_server::world::sav::from_bytes(&bytes)
            .map_err(|e| Failure::Invariant { what: "save-unreadable".into(), detail: e.to_string() })?;
        let w = self.w;
        let mut loaded = catch_unwind(AssertUnwindSafe(|| w.sim_with_save(sav))).map_err(|_| take_panic())?;
        let no_growth = oracle::Baseline { entities: usize::MAX / 4, colliders: usize::MAX / 4 };
        let bad = oracle::check(loaded.world_mut(), &no_growth).into_iter().find(|f| !allowed(&f.signature()));
        match bad {
            Some(Failure::Invariant { what, detail }) => Err(Failure::Invariant { what: format!("after-load-{what}"), detail }),
            Some(f) => Err(f),
            None => Ok(()),
        }
    }

    fn connect(&mut self, conn: u64) -> Result<(), Failure> {
        let addr = SocketAddr::from(([127, 0, (conn >> 8) as u8, conn as u8], 40_000 + (conn % 20_000) as u16));
        self.now += PACKET_GAP;
        self.step(vec![NetEvent::Connected { conn: ConnId(conn), addr }])
    }

    fn join(&mut self, conn: u64, userid: u64) -> Result<(), Failure> {
        self.connect(conn)?;
        let info = GiveUserInformation {
            userid,
            protocol: PROTOCOL,
            os: "windows".into(),
            username: format!("fuzz{conn}"),
            token: vec![7; 32],
            language: "en".into(),
            ..Default::default()
        };
        let ready = Ready(ClientReady { global_networking: true, ..Default::default() });
        for p in [info.encode(), ready.encode()] {
            self.send(conn, vec![p.unwrap_or_default()])?;
        }
        self.advance(LOAD)?;
        for _ in 0..LOAD_POLLS {
            if probe::loaded(self.sim.world(), conn) || self.gone.contains(&conn) {
                break;
            }
            self.advance(Duration::from_millis(100))?;
        }
        if let Some(tick) = probe::tick(self.sim.world_mut(), conn, true) {
            self.send(conn, vec![tick])?;
        }
        self.advance(Duration::from_millis(100))?;
        self.joins += 1;
        self.awake += u64::from(probe::awake(self.sim.world(), conn));
        Ok(())
    }

    fn send(&mut self, conn: u64, packets: Vec<Vec<u8>>) -> Result<(), Failure> {
        self.now += PACKET_GAP;
        let c = ConnId(conn);
        let events = packets.into_iter().map(|d| NetEvent::Message { conn: c, data: Bytes::from(d) }).collect();
        self.step(events)
    }

    /// A kick between the probe and [`PROBE_WAIT`] later is the failure; a connection the junk
    /// already got kicked has nothing to probe.
    fn probe(&mut self, conn: u64) -> Result<(), Failure> {
        if self.gone.contains(&conn) {
            return Ok(());
        }
        let Some(tick) = probe::tick(self.sim.world_mut(), conn, false) else {
            return Ok(());
        };
        self.send(conn, vec![tick])?;
        self.advance(PROBE_WAIT)?;
        match self.kicked.get(&conn) {
            Some(reason) => Err(Failure::KickOnValid { reason: reason.clone() }),
            None => Ok(()),
        }
    }

    /// Steps through every sim deadline up to `now + dt`.
    pub fn advance(&mut self, dt: Duration) -> Result<(), Failure> {
        let end = self.now + dt;
        loop {
            let next = self.sim.next_deadline().max(self.now);
            if next > end {
                break;
            }
            self.now = next;
            self.step(Vec::new())?;
            if next == end {
                break;
            }
        }
        self.now = end;
        Ok(())
    }

    /// A step that handles client input must finish in `slow_ms`; a timer-only one gets
    /// [`TIMER_SLACK`]× that, since periodic world work (the spawn populations' tick places
    /// hundreds of entities) is not the junk's doing.
    fn step(&mut self, events: Vec<NetEvent>) -> Result<(), Failure> {
        let limit = if events.is_empty() { self.limits.slow_ms * TIMER_SLACK } else { self.limits.slow_ms };
        let now = self.now;
        let t0 = Stopwatch::start();
        let sim = &mut self.sim;
        let out = catch_unwind(AssertUnwindSafe(|| sim.step(now, events))).map_err(|_| take_panic())?;
        let ms = t0.elapsed().as_millis();
        self.steps += 1;
        if trace() && ms >= 10 {
            let ents = self.sim.world().entities().len();
            eprintln!("step {} at {:.3}s during {}: {ms} ms ({ents} entities)", self.steps, now.as_secs_f64(), self.op_label);
        }
        if ms > limit && self.steps > self.limits.warm_steps {
            return Err(Failure::Slow { ms, op: self.op_label.clone() });
        }
        self.absorb(out)
    }

    fn absorb(&mut self, out: Vec<NetCommand>) -> Result<(), Failure> {
        let mut bytes = 0;
        for cmd in out {
            match cmd {
                NetCommand::Send { conn, data, .. } => {
                    bytes += data.len();
                    if packet_type(&data).ok() == Some(MessageType::DisconnectReason) {
                        let reason = DisconnectReason::decode(&data).map_or_else(|e| format!("<{e}>"), |r| r.0);
                        self.kicked.entry(conn.0).or_insert(reason);
                    }
                }
                NetCommand::Close { conn } => {
                    self.gone.insert(conn.0);
                }
            }
        }
        if bytes > OUT_BYTES_LIMIT {
            return Err(Failure::Growth { what: "outbound-bytes".into(), detail: format!("{bytes} bytes in one step") });
        }
        Ok(())
    }
}

/// `FUZZ_TRACE=1`: every step of 10 ms or more on stderr.
fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FUZZ_TRACE").is_some())
}

/// The op's kind (and RPC name id), for the slow oracle's signature.
fn label(op: &Op) -> String {
    match op {
        Op::Send { note, .. } | Op::Flood { note, .. } if !note.is_empty() => {
            note.split(':').next().unwrap_or("send").to_owned()
        }
        _ => serde_json::to_value(op)
            .ok()
            .and_then(|v| v.get("op").and_then(|s| s.as_str().map(str::to_owned)))
            .unwrap_or_default(),
    }
}
