//! RakNet-layer mode: rsf-raknet's sans-IO [`rsf_raknet::Server`] fed by real clients on a
//! virtual clock, one of them honest (its last message must still arrive), one whose datagrams
//! get corrupted, plus crafted datagrams from it and from spoofed addresses.

mod craft;
pub mod rig;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use bytes::Bytes;
use rsf_raknet::{Client, Config, Priority, Profile, Reliability};
use serde::{Deserialize, Serialize};

use crate::campaign::Stats;
use crate::failure::Failure;
use crate::minimize::ddmin;
use crate::report::{Finding, markdown, merge};
use crate::rng::Rng;
use rig::{ROp, Rig, addr};

const TICK_US: u64 = 10_000;
const SLOW_MS: u128 = 100;
const HONEST: u16 = 50_001;
const NOISY: u16 = 50_002;

#[derive(Serialize, Deserialize)]
struct RCase {
    seed: u64,
    ops: Vec<ROp>,
}

struct Live {
    rig: Rig,
    now_us: u64,
    clients: Vec<(u16, Client)>,
    seq: u32,
}

impl Live {
    fn now(&self) -> Instant {
        self.rig.base + Duration::from_micros(self.now_us)
    }

    /// One exchange: clients' datagrams (the noisy one's maybe corrupted), a poll, a timeout.
    fn tick(&mut self, rng: &mut Rng, noise: f64) -> Result<(), Failure> {
        let now = self.now();
        let mut out = Vec::new();
        for i in 0..self.clients.len() {
            let port = self.clients[i].0;
            while let Some(d) = self.clients[i].1.poll_transmit(now) {
                let mut d = d.to_vec();
                if port == NOISY && rng.chance(noise) {
                    if rng.chance(0.2) {
                        continue;
                    }
                    craft::corrupt(rng, &mut d);
                }
                self.rig.datagram(port, self.now_us, &d, &mut out)?;
            }
        }
        self.rig.apply(ROp::Poll { at_us: self.now_us }, &mut out)?;
        for (to, d) in out {
            if let Some((_, c)) = self.clients.iter_mut().find(|(p, _)| addr(*p) == to) {
                c.handle_datagram(now, d);
            }
        }
        self.now_us += TICK_US;
        let now = self.now();
        self.rig.apply(ROp::Timeout { at_us: self.now_us }, &mut Vec::new())?;
        for (_, c) in &mut self.clients {
            c.handle_timeout(now);
        }
        Ok(())
    }

    fn send(&mut self, port: u16, rng: &mut Rng) {
        let n = if rng.chance(0.1) { rng.range(2000, 300_000) } else { rng.range(1, 400) };
        let mut body = rng.bytes(n);
        body[0] = 0x8c;
        let rel = *rng.pick(&[Reliability::ReliableOrdered, Reliability::Reliable, Reliability::Unreliable]).unwrap_or(&Reliability::Reliable);
        if let Some((_, c)) = self.clients.iter_mut().find(|(p, _)| *p == port) {
            c.send(Bytes::from(body), rel, rng.below(4) as u8, Priority::Normal);
        }
    }

    /// Crafted junk from the noisy peer or a spoofed one.
    fn inject(&mut self, rng: &mut Rng) -> Result<(), Failure> {
        let from = if rng.chance(0.5) { NOISY } else { 40_000 + rng.below(2000) as u16 };
        self.seq = self.seq.wrapping_add(rng.range(1, 3000) as u32);
        let ds = match rng.below(6) {
            0 => vec![craft::acks(rng, false)],
            1 => vec![craft::acks(rng, true)],
            2 => vec![craft::frames(rng, self.seq)],
            3 => {
                let id = rng.u64() as u16;
                craft::split_flood(rng, self.seq, id)
            }
            4 => vec![craft::offline(rng)],
            _ => vec![craft::garbage(rng)],
        };
        let mut out = Vec::new();
        for d in ds {
            self.rig.datagram(from, self.now_us, &d, &mut out)?;
        }
        Ok(())
    }
}

/// One seed: both clients join, junk rounds, then the honest client's message must arrive.
fn case(seed: u64) -> (Vec<ROp>, Option<Failure>) {
    let mut rng = Rng::new(seed);
    let base = Instant::now();
    let mut live = Live { rig: Rig::new(base, SLOW_MS), now_us: 0, clients: Vec::new(), seq: 0 };
    for port in [HONEST, NOISY] {
        let cfg = Config::new(u64::from(port), Profile::RUST);
        live.clients.push((port, Client::new(cfg, rig::addr(28015), base)));
    }
    let noise = *rng.pick(&[0.05, 0.3, 0.8]).unwrap_or(&0.3);
    let r = (|| {
        for _ in 0..40 {
            live.tick(&mut rng, 0.0)?;
        }
        for _ in 0..rng.range(20, 300) {
            for port in [HONEST, NOISY] {
                if rng.chance(0.3) {
                    live.send(port, &mut rng);
                }
            }
            for _ in 0..rng.below(3) {
                live.inject(&mut rng)?;
            }
            live.tick(&mut rng, noise)?;
        }
        live.rig.apply(ROp::Mark, &mut Vec::new())?;
        if let Some((_, c)) = live.clients.iter_mut().find(|(p, _)| *p == HONEST) {
            c.send(Bytes::from_static(b"\x8cprobe"), Reliability::ReliableOrdered, 0, Priority::Immediate);
        }
        for _ in 0..100 {
            live.tick(&mut rng, noise)?;
        }
        live.rig.apply(ROp::Expect { from: HONEST }, &mut Vec::new())
    })();
    (std::mem::take(&mut live.rig.ops), r.err())
}

/// Returns false when it found failures (written to `<out>/raknet-<sig>/`).
pub fn run(seconds: f64, seed0: u64, out: &Path) -> Result<bool, String> {
    let started = Instant::now();
    let mut found: BTreeMap<String, Finding> = BTreeMap::new();
    let mut stats = Stats::default();
    let mut seed = seed0;
    while started.elapsed().as_secs_f64() < seconds {
        let (ops, fail) = case(seed);
        stats.sims += 1;
        stats.ops += ops.len() as u64;
        if let Some(f) = fail {
            let sig = format!("raknet-{}", f.signature());
            eprintln!("fuzz raknet: seed {seed}: {}", f.detail());
            let mut finding = Finding { sig: sig.clone(), detail: f.detail(), count: 1, seeds: vec![seed], ops_full: ops.len(), ops_min: ops.len(), reproduced: false };
            if !found.contains_key(&sig) {
                finding.reproduced = fails_as(&ops, &sig);
                let min = if finding.reproduced { ddmin(&ops, Duration::from_secs(30), |o| fails_as(o, &sig)) } else { ops.clone() };
                finding.ops_min = min.len();
                save(out, &sig, &f, &RCase { seed, ops: min })?;
            }
            merge(&mut found, finding);
        }
        seed += 1;
    }
    let md = markdown(&found, &stats, started.elapsed().as_secs_f64(), "raknet");
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    std::fs::write(out.join("report-raknet.md"), &md).map_err(|e| e.to_string())?;
    print!("{md}");
    Ok(found.is_empty())
}

fn fails_as(ops: &[ROp], sig: &str) -> bool {
    rig::replay(ops, SLOW_MS).is_some_and(|g| format!("raknet-{}", g.signature()) == sig)
}

fn save(out: &Path, sig: &str, f: &Failure, c: &RCase) -> Result<(), String> {
    let d = out.join(sig);
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let s = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    std::fs::write(d.join("case.json"), s).map_err(|e| e.to_string())?;
    let text = format!("{}\nseed {}, {} ops\nrepro: cargo run -q --profile sim -p fuzz -- raknet-repro {}\n", f.detail(), c.seed, c.ops.len(), d.join("case.json").display());
    std::fs::write(d.join("failure.txt"), text).map_err(|e| e.to_string())
}

/// `fuzz raknet-repro <case.json>`.
pub fn repro(p: &Path) -> Result<bool, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let c: RCase = serde_json::from_str(&s).map_err(|e| e.to_string())?;
    match rig::replay(&c.ops, SLOW_MS) {
        Some(f) => {
            println!("{}: {}", f.signature(), f.detail());
            Ok(false)
        }
        None => {
            println!("no failure ({} ops)", c.ops.len());
            Ok(true)
        }
    }
}
