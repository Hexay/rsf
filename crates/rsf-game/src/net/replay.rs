//! `--replay <tap.jsonl>`: feeds a recorded capture's server -> client packets for one
//! connection through `rsf_net` decoding into the entity feed, paced like the recording
//! (`speed` x) or as fast as possible (speed 0). Record format: `rsf_net::tap`.

use bevy::log::{info, warn};
use crossbeam_channel::{Receiver, unbounded};
use rsf_net::tap::{self, Record};
use rsf_net::{Direction, Packet};
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct ReplayOptions {
    pub path: PathBuf,
    pub speed: f32,
    /// Connection to follow; default: the one sent the most `Entities`.
    pub conn: Option<u64>,
}

/// The connection that received the most `Entities` packets, a real client before the RustRelay
/// fake spectator (docs/net/TAP.md).
fn busiest_conn(records: &[Record]) -> Option<u64> {
    let mut n: BTreeMap<u64, (bool, usize)> = BTreeMap::new();
    for r in records.iter().filter(|r| r.ty == "Entities") {
        let e = n.entry(r.conn).or_default();
        e.0 |= r.fake || r.conn == FAKE_SPECTATOR;
        e.1 += 1;
    }
    for (conn, (fake, count)) in &n {
        info!(
            "capture conn {conn}: {count} Entities{}",
            if *fake { " (fake spectator)" } else { "" }
        );
    }
    n.into_iter()
        .max_by_key(|(_, (fake, c))| (!fake, *c))
        .map(|(conn, _)| conn)
}

/// `RustRelayFakePlayer`'s connection guid.
const FAKE_SPECTATOR: u64 = 18_446_744_072_328_424_364;

/// Reads the capture and starts the thread feeding its packets; ends when they run out.
pub fn spawn_replay_thread(o: ReplayOptions) -> io::Result<Receiver<Packet>> {
    let text = std::fs::read_to_string(&o.path)?;
    let records: Vec<Record> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| tap::parse(l).ok())
        .filter(|r| r.dir == "out")
        .collect();
    let conn = o
        .conn
        .or_else(|| busiest_conn(&records))
        .ok_or_else(|| io::Error::other("capture has no Entities packets"))?;
    let records: Vec<Record> = records.into_iter().filter(|r| r.conn == conn).collect();
    info!(
        "replaying {} packets for conn {conn} from {}",
        records.len(),
        o.path.display()
    );
    let (tx, rx) = unbounded();
    std::thread::Builder::new()
        .name("rsf-replay".into())
        .spawn(move || {
            let (start, t0) = (Instant::now(), records.first().map_or(0.0, |r| r.t));
            let mut bad = 0usize;
            for r in records {
                if o.speed > 0.0 {
                    let due = Duration::from_secs_f64(((r.t - t0) / o.speed as f64).max(0.0));
                    if let Some(wait) = due.checked_sub(start.elapsed()) {
                        std::thread::sleep(wait);
                    }
                }
                match Packet::decode(Direction::ServerToClient, &r.raw) {
                    Ok(p) => {
                        if tx.send(p).is_err() {
                            return;
                        }
                    }
                    Err(_) => bad += 1,
                }
            }
            if bad > 0 {
                warn!("replay: {bad} packets did not decode");
            }
            info!("replay finished");
        })?;
    Ok(rx)
}
