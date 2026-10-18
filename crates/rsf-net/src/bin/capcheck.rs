//! capcheck: decode every packet of a tap capture with rsf-net, re-encode it, and count per
//! (direction, type) how many are byte-exact, mismatched or undecodable. Exit 1 on any non-exact.
//! Usage: `capcheck <tap.jsonl>`. See docs/net/TAP.md.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::process::ExitCode;

use rsf_net::{Direction, NetResult, Packet, Tick, TickStream};

#[derive(Default)]
struct Stats {
    exact: u64,
    mismatch: u64,
    undecodable: u64,
    first_mismatch: Option<String>,
    first_error: Option<String>,
}

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: capcheck <tap.jsonl>");
        return ExitCode::from(2);
    };
    match run(&path) {
        Ok(clean) if clean => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("capcheck: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(path: &str) -> Result<bool, String> {
    let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let mut stats: BTreeMap<(String, String), Stats> = BTreeMap::new();
    let mut ticks: HashMap<u64, (TickStream, bool)> = HashMap::new();
    let mut lines = 0u64;
    for (i, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| format!("line {}: {e}", i + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        lines += 1;
        let rec = rsf_net::tap::parse(&line).map_err(|e| format!("line {}: {e}", i + 1))?;
        let dir = match rec.dir.as_str() {
            "out" => Direction::ServerToClient,
            "in" => Direction::ClientToServer,
            d => return Err(format!("line {}: bad dir {d}", i + 1)),
        };
        let s = stats.entry((rec.dir.clone(), rec.ty.clone())).or_default();
        let tick = dir == Direction::ClientToServer && rec.ty == "Tick";
        let result = if tick {
            reencode_tick(ticks.entry(rec.conn).or_default(), &rec.raw)
        } else {
            Packet::decode(dir, &rec.raw).and_then(|p| p.encode())
        };
        match result {
            Ok(b) if b == rec.raw => s.exact += 1,
            Ok(b) => {
                s.mismatch += 1;
                s.first_mismatch
                    .get_or_insert_with(|| describe_mismatch(i + 1, &rec.raw, &b));
            }
            Err(e) => {
                s.undecodable += 1;
                s.first_error.get_or_insert_with(|| {
                    format!("line {}: {e} [{}]", i + 1, hex_head(&rec.raw, 48))
                });
            }
        }
    }
    Ok(report(path, lines, &stats))
}

/// Decode against this connection's baseline, then re-encode against the same baseline; the
/// connection's first tick has none (`Tick::encode`).
fn reencode_tick(stream: &mut (TickStream, bool), raw: &[u8]) -> NetResult<Vec<u8>> {
    let (ticks, seen) = stream;
    let prev = std::mem::replace(seen, true).then(|| ticks.baseline.clone());
    let t = ticks.decode(raw)?;
    Tick::encode(&t, prev.as_ref())
}

fn report(path: &str, lines: u64, stats: &BTreeMap<(String, String), Stats>) -> bool {
    println!("capcheck {path}: {lines} packets");
    println!(
        "{:<4} {:<24} {:>9} {:>9} {:>9} {:>9}",
        "dir", "type", "total", "exact", "mismatch", "undecod"
    );
    let mut totals = [0u64; 3];
    for ((dir, ty), s) in stats {
        println!(
            "{dir:<4} {ty:<24} {:>9} {:>9} {:>9} {:>9}",
            s.exact + s.mismatch + s.undecodable,
            s.exact,
            s.mismatch,
            s.undecodable
        );
        totals[0] += s.exact;
        totals[1] += s.mismatch;
        totals[2] += s.undecodable;
    }
    println!(
        "{:<29} {:>9} {:>9} {:>9} {:>9}",
        "all",
        totals.iter().sum::<u64>(),
        totals[0],
        totals[1],
        totals[2]
    );
    for ((dir, ty), s) in stats {
        if let Some(m) = &s.first_mismatch {
            println!("\nfirst mismatch {dir} {ty}: {m}");
        }
        if let Some(e) = &s.first_error {
            println!("\nfirst undecodable {dir} {ty}: {e}");
        }
    }
    totals[1] == 0 && totals[2] == 0
}

fn describe_mismatch(line: usize, raw: &[u8], ours: &[u8]) -> String {
    let at = raw
        .iter()
        .zip(ours)
        .position(|(a, b)| a != b)
        .unwrap_or(raw.len().min(ours.len()));
    let lo = at.saturating_sub(16);
    format!(
        "line {line}: {} bytes captured, {} re-encoded, first diff at {at}\n  game: {}\n  ours: {}",
        raw.len(),
        ours.len(),
        hex_head(&raw[lo..], 40),
        hex_head(&ours[lo.min(ours.len())..], 40)
    )
}

fn hex_head(b: &[u8], n: usize) -> String {
    let mut s: String = b.iter().take(n).map(|x| format!("{x:02x}")).collect();
    if b.len() > n {
        s.push('…');
    }
    s
}
