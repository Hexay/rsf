//! The RakNet server under test and the exact sequence of calls made on it, so a case replays
//! without the clients that produced it.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use bytes::Bytes;
use rsf_raknet::{Profile, Server, ServerConfig, ServerEvent};
use serde::{Deserialize, Serialize};

use crate::case::{hex, unhex};
use crate::failure::{Failure, take_panic};

/// Datagrams one poll may drain before the server counts as flooding.
const POLL_CAP: usize = 200_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ROp {
    Datagram { from: u16, at_us: u64, hex: String },
    Poll { at_us: u64 },
    Timeout { at_us: u64 },
    /// Forgets which peers' messages arrived.
    Mark,
    /// A message from `from` must have arrived since the previous mark.
    Expect { from: u16 },
}

pub fn addr(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

pub fn config() -> ServerConfig {
    ServerConfig { cookie_secret: 0x5EED, ..ServerConfig::new(1, Profile::RUST) }
}

pub struct Rig {
    pub server: Server,
    pub base: Instant,
    pub ops: Vec<ROp>,
    pub slow_ms: u128,
    seen: HashSet<SocketAddr>,
    pub dropped: Vec<(SocketAddr, String)>,
}

impl Rig {
    pub fn new(base: Instant, slow_ms: u128) -> Self {
        Self { server: Server::new(config(), base), base, ops: Vec::new(), slow_ms, seen: HashSet::new(), dropped: Vec::new() }
    }

    fn at(&self, us: u64) -> Instant {
        self.base + Duration::from_micros(us)
    }

    /// Applies (and records) one op; `out` gets what a poll sent.
    pub fn apply(&mut self, op: ROp, out: &mut Vec<(SocketAddr, Bytes)>) -> Result<(), Failure> {
        let t0 = crate::cputime::Stopwatch::start();
        let r = match &op {
            ROp::Datagram { from, at_us, hex } => {
                let (now, data) = (self.at(*at_us), Bytes::from(unhex(hex).unwrap_or_default()));
                let s = &mut self.server;
                catch_unwind(AssertUnwindSafe(|| s.handle_datagram(now, addr(*from), data))).map_err(|_| take_panic())
            }
            ROp::Poll { at_us } => {
                let now = self.at(*at_us);
                let s = &mut self.server;
                let r = catch_unwind(AssertUnwindSafe(|| {
                    let mut v = Vec::new();
                    while v.len() <= POLL_CAP
                        && let Some(d) = s.poll_transmit(now)
                    {
                        v.push(d);
                    }
                    v
                }));
                match r {
                    Ok(v) if v.len() > POLL_CAP => Err(Failure::Growth {
                        what: "raknet-poll".into(),
                        detail: format!("more than {POLL_CAP} datagrams in one poll"),
                    }),
                    Ok(v) => {
                        out.extend(v);
                        Ok(())
                    }
                    Err(_) => Err(take_panic()),
                }
            }
            ROp::Timeout { at_us } => {
                let now = self.at(*at_us);
                let s = &mut self.server;
                catch_unwind(AssertUnwindSafe(|| s.handle_timeout(now))).map_err(|_| take_panic())
            }
            ROp::Mark => {
                self.seen.clear();
                Ok(())
            }
            ROp::Expect { from } => {
                if self.seen.contains(&addr(*from)) {
                    Ok(())
                } else {
                    let why = self.dropped.iter().find(|d| d.0 == addr(*from)).map_or("not delivered", |d| d.1.as_str());
                    Err(Failure::KickOnValid { reason: format!("raknet: valid message lost ({why})") })
                }
            }
        };
        let ms = t0.elapsed().as_millis();
        let kind = match &op {
            ROp::Datagram { .. } => "datagram",
            ROp::Poll { .. } => "poll",
            ROp::Timeout { .. } => "timeout",
            ROp::Mark | ROp::Expect { .. } => "expect",
        };
        self.ops.push(op);
        r?;
        while let Some(ev) = self.server.poll_event() {
            match ev {
                ServerEvent::Message(a, _) => {
                    self.seen.insert(a);
                }
                ServerEvent::Disconnected(a, why) => self.dropped.push((a, format!("{why:?}"))),
                _ => {}
            }
        }
        if ms > self.slow_ms {
            return Err(Failure::Slow { ms, op: format!("raknet-{kind}") });
        }
        Ok(())
    }

    pub fn datagram(&mut self, from: u16, at_us: u64, data: &[u8], out: &mut Vec<(SocketAddr, Bytes)>) -> Result<(), Failure> {
        self.apply(ROp::Datagram { from, at_us, hex: hex(data) }, out)
    }
}

/// Replays recorded ops on a fresh server.
pub fn replay(ops: &[ROp], slow_ms: u128) -> Option<Failure> {
    let mut rig = Rig::new(Instant::now(), slow_ms);
    let mut sink = Vec::new();
    ops.iter().find_map(|op| {
        sink.clear();
        rig.apply(op.clone(), &mut sink).err()
    })
}
