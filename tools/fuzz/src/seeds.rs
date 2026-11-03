//! The seed pool's corpus half: real client→server packets from the corpus taps, a few samples
//! per message type / RPC name / console command, each with what its target was on vanilla (own
//! player or a prefab), so the generator can aim it at the matching entity in our world. The
//! other half is synthesized (`synth.rs`); a missing corpus leaves only that.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use rsf_net::tap::{self, Record};
use rsf_net::{ConsoleCommandC2S, Direction, Packet, Payload, RpcMessage};
use serde::{Deserialize, Serialize};

use crate::case::{hex, unhex};

/// Samples kept per key.
const PER_KEY: usize = 12;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Seed {
    pub ty: String,
    /// RPC name id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<u32>,
    /// The RPC targeted the sender's own player.
    #[serde(default)]
    pub own: bool,
    /// The RPC target's prefab id, when vanilla had sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab: Option<u32>,
    /// The entity type the RPC is declared on (synthesized seeds have no vanilla prefab).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    pub hex: String,
}

impl Seed {
    pub fn raw(&self) -> Vec<u8> {
        unhex(&self.hex).unwrap_or_default()
    }
}

#[derive(Default)]
struct Conn {
    userid: u64,
    own: Option<u64>,
    prefabs: HashMap<u64, u32>,
}

/// Streams every `out/corpus/*/tap.jsonl` into `out` (JSONL).
pub fn extract(corpus: &Path, out: &Path) -> Result<usize, String> {
    let mut taps: Vec<_> = std::fs::read_dir(corpus)
        .map_err(|e| format!("{}: {e}", corpus.display()))?
        .filter_map(|e| e.ok().map(|e| e.path().join("tap.jsonl")))
        .filter(|p| p.exists())
        .collect();
    taps.sort();
    let mut keep: BTreeMap<String, (u64, Vec<Seed>)> = BTreeMap::new();
    for t in &taps {
        eprintln!("seeds: {}", t.display());
        scan(t, &mut keep)?;
    }
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut f = File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut n = 0;
    for (_, (_, seeds)) in keep {
        for s in seeds {
            let line = serde_json::to_string(&s).map_err(|e| e.to_string())?;
            writeln!(f, "{line}").map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    Ok(n)
}

fn scan(path: &Path, keep: &mut BTreeMap<String, (u64, Vec<Seed>)>) -> Result<(), String> {
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut conns: HashMap<u64, Conn> = HashMap::new();
    for line in BufReader::new(f).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(r) = tap::parse(&line) else { continue };
        if r.fake || r.conn == 0 {
            continue;
        }
        let c = conns.entry(r.conn).or_default();
        if r.dir == "out" {
            learn(c, &r);
            continue;
        }
        let Some(seed) = seed_of(c, &r) else { continue };
        let key = match (&seed.name, seed.ty.as_str()) {
            (Some(n), _) => format!("rpc:{n}"),
            (None, "ConsoleCommand") => format!("cmd:{}", command_name(&r.raw)),
            (None, ty) => format!("ty:{ty}"),
        };
        let (seen, v) = keep.entry(key).or_default();
        *seen += 1;
        // Keeps the first few, then every 2^k-th: early and late samples of a long session.
        if v.len() < PER_KEY / 2 || (v.len() < PER_KEY && seen.is_power_of_two()) {
            v.push(seed);
        }
    }
    Ok(())
}

fn learn(c: &mut Conn, r: &Record) {
    if r.ty != "Entities" || (c.own.is_some() && c.prefabs.len() > 50_000) {
        return;
    }
    if let Ok(Packet::Entities(e)) = Packet::decode(Direction::ServerToClient, &r.raw) {
        let Some(n) = e.entity.base_networkable.as_ref() else { return };
        c.prefabs.insert(n.uid.0, n.prefab_id);
        if c.own.is_none() && e.entity.base_player.as_ref().is_some_and(|b| b.userid == c.userid && c.userid != 0) {
            c.own = Some(n.uid.0);
        }
    }
}

fn seed_of(c: &mut Conn, r: &Record) -> Option<Seed> {
    let mut s = Seed { ty: r.ty.clone(), hex: hex(&r.raw), ..Seed::default() };
    match r.ty.as_str() {
        "GiveUserInformation" => {
            if let Ok(Packet::GiveUserInformation(g)) = Packet::decode(Direction::ClientToServer, &r.raw) {
                c.userid = g.userid;
            }
        }
        "RPCMessage" => {
            let m = RpcMessage::decode(&r.raw).ok()?;
            s.name = Some(m.name_id);
            s.own = Some(m.entity) == c.own;
            s.prefab = c.prefabs.get(&m.entity).copied();
        }
        _ => {}
    }
    Some(s)
}

fn command_name(raw: &[u8]) -> String {
    ConsoleCommandC2S::decode(raw)
        .map(|c| c.0.split_whitespace().next().unwrap_or("").to_lowercase())
        .unwrap_or_default()
}

pub fn load(p: &Path) -> Result<Vec<Seed>, String> {
    let f = File::open(p).map_err(|e| format!("{}: {e} (run `fuzz seeds` first)", p.display()))?;
    BufReader::new(f)
        .lines()
        .map(|l| {
            let l = l.map_err(|e| e.to_string())?;
            serde_json::from_str(&l).map_err(|e| format!("{}: {e}", p.display()))
        })
        .collect()
}
