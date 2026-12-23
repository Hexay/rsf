//! A det run's send stream: per connection (ordinal of first appearance), every server→client message
//! in send order with its frame, compared byte for byte. Vanilla's is tap.jsonl's `dir:out` records
//! (`sf` − det.jsonl's start frame); ours' is `sends.jsonl`, written by `run.rs` from each step's
//! commands. `parting.rs` compares them.
//! Only sends that reach a connection count: vanilla's recipient-less writes are dropped.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use rsf_net::{Direction, Packet};
use rsf_server::net::NetCommand;
use serde_json::{Value, json};

use super::parting::{Judged, diverge};
use super::threaded::{self, Seen};
use crate::regress::{flag, parse_flags};

pub const OURS: &str = "sends.jsonl";

#[derive(Debug, Clone)]
pub struct Msg {
    pub f: i64,
    pub ty: u8,
    pub len: usize,
    pub h: String,
    /// RPC name id: the join span's StartLoading / FinishLoading markers.
    pub rpc: Option<u32>,
    /// Entity id: a span's stream key.
    pub ent: Option<u64>,
    /// Vanilla's side only: the evidence `threaded.rs` reads.
    pub seen: Option<Seen>,
}

/// The same send: bytes and frame.
impl PartialEq for Msg {
    fn eq(&self, o: &Self) -> bool {
        (self.f, self.ty, self.len, &self.h) == (o.f, o.ty, o.len, &o.h)
    }
}

/// `(rpc, ent)` of a send.
fn tag(p: Option<&Packet>) -> (Option<u32>, Option<u64>) {
    match p {
        Some(Packet::RpcMessage(r)) => (Some(r.name_id), Some(r.entity)),
        Some(Packet::Entities(e)) => (None, e.entity.base_networkable.as_ref().map(|n| n.uid.0)),
        Some(Packet::EntityDestroy(d)) => (None, Some(d.id)),
        Some(Packet::GroupChange(g)) => (None, Some(g.id)),
        _ => (None, None),
    }
}

fn decode(data: &[u8]) -> Option<Packet> {
    Packet::decode(Direction::ServerToClient, data).ok()
}

/// `RSF_DET_SENDS_RAW=1` adds each send's bytes as hex (`raw`), to decode a differing send.
pub struct Writer(BufWriter<std::fs::File>, bool);

impl Writer {
    pub fn create(p: &Path) -> Result<Self, String> {
        let raw = std::env::var_os("RSF_DET_SENDS_RAW").is_some_and(|v| v == "1");
        Ok(Self(BufWriter::new(std::fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()))?), raw))
    }

    /// Vanilla frame `f`'s commands (ours' step f+1).
    pub fn step(&mut self, f: i64, cmds: &[NetCommand]) -> Result<(), String> {
        for c in cmds {
            let NetCommand::Send { conn, data, .. } = c else { continue };
            let ord = conn.0.wrapping_sub(rsf_server::determinism::input::CONN_BASE);
            let (rpc, ent) = tag(decode(data).as_ref());
            let mut rec = json!({ "f": f, "c": ord, "ty": data.first().copied().unwrap_or(0), "len": data.len(), "h": hash(data), "r": rpc, "e": ent });
            if self.1 {
                rec["raw"] = data.iter().map(|b| format!("{b:02x}")).collect::<String>().into();
            }
            writeln!(self.0, "{rec}").map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.0.flush().map_err(|e| e.to_string())
    }
}

fn hash(b: &[u8]) -> String {
    blake3::hash(b).to_hex()[..16].to_owned()
}

fn lines(p: &Path) -> Result<impl Iterator<Item = String>, String> {
    let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(BufReader::new(f).lines().map_while(Result::ok))
}

/// det.jsonl's `"start":<frame>`: vanilla's Time.frameCount at the det start.
fn start_frame(det: &Path) -> Result<i64, String> {
    lines(det)?
        .find_map(|l| serde_json::from_str::<Value>(&l).ok().and_then(|v| v["start"].as_i64()))
        .ok_or(format!("{}: no start line", det.display()))
}

/// Per connection ordinal, its sends.
type Conns = Vec<Vec<Msg>>;

/// Per connection ordinal, vanilla's sends, and the message names by id byte.
fn vanilla(store: &Path) -> Result<(Conns, HashMap<u8, String>), String> {
    let start = start_frame(&store.join("det.jsonl"))?;
    let (mut conns, mut ord, mut names) = (Vec::<Vec<Msg>>::new(), HashMap::new(), HashMap::new());
    for l in lines(&store.join("tap.jsonl"))? {
        if !l.contains("\"conn\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
        let Some(c) = v["conn"].as_i64() else { continue };
        // the tap logs a recipient-less write as conn 0, `to` 0
        if v["to"].as_i64() == Some(0) {
            continue;
        }
        let n = *ord.entry(c).or_insert_with(|| {
            conns.push(Vec::new());
            conns.len() - 1
        });
        if v["dir"] != "out" {
            continue;
        }
        let raw = v["raw"].as_str().and_then(unhex).ok_or(format!("tap.jsonl: send without raw bytes: {l:.120}"))?;
        let ty = raw.first().copied().unwrap_or(0);
        names.entry(ty).or_insert_with(|| v["type"].as_str().unwrap_or("?").to_owned());
        let packet = decode(&raw);
        let (rpc, ent) = tag(packet.as_ref());
        let seen = packet.as_ref().and_then(threaded::seen);
        conns[n].push(Msg { f: v["sf"].as_i64().unwrap_or(0) - start, ty, len: raw.len(), h: hash(&raw), rpc, ent, seen });
    }
    let spawned = spawns(&store.join("det-spawns.jsonl"))?;
    for c in &mut conns {
        threaded::mark_queued(c, &spawned);
    }
    Ok((conns, names))
}

/// (frame, net id) of every spawn in vanilla's spawn log.
fn spawns(p: &Path) -> Result<HashSet<(i64, u64)>, String> {
    let rows = lines(p)?.filter(|l| l.contains("\"ev\":\"spawn\"")).filter_map(|l| serde_json::from_str::<Value>(&l).ok());
    Ok(rows.filter_map(|v| Some((v["f"].as_i64()?, v["id"].as_u64()?))).collect())
}

fn ours(p: &Path) -> Result<Vec<Vec<Msg>>, String> {
    let mut conns: Vec<Vec<Msg>> = Vec::new();
    for l in lines(p)? {
        let v: Value = serde_json::from_str(&l).map_err(|e| format!("{}: {e}", p.display()))?;
        let c = v["c"].as_u64().unwrap_or(0) as usize;
        if conns.len() <= c {
            conns.resize(c + 1, Vec::new());
        }
        let ty = v["ty"].as_u64().unwrap_or(0) as u8;
        let (rpc, ent) = (v["r"].as_u64().map(|r| r as u32), v["e"].as_u64());
        conns[c].push(Msg { f: v["f"].as_i64().unwrap_or(0), ty, len: v["len"].as_u64().unwrap_or(0) as usize, h: v["h"].as_str().unwrap_or("").to_owned(), rpc, ent, seen: None });
    }
    Ok(conns)
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| s.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect()
}

/// The earliest frame where a connection's sends part: bytes, frame or order.
pub fn first(store: &Path, out: &Path) -> Result<Judged, String> {
    let (van, names) = vanilla(store)?;
    Ok(diverge(&van, &ours(&out.join(OURS))?, &names, true))
}

/// `replay det sends <vanilla run> <run> [--exact]`: the sends stream alone, against ours' run dir or a second
/// vanilla run of the same recording. `--exact` leaves the threaded-snapshot rule out.
pub fn compare(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &["exact"])?;
    let [store, run] = pos.as_slice() else { return Err("usage: replay det sends <vanilla run> <run> [--exact]".into()) };
    let (van, names) = vanilla(Path::new(store))?;
    let run = Path::new(run);
    let other = if run.join(OURS).is_file() { ours(&run.join(OURS))? } else { vanilla(run)?.0 };
    let j = diverge(&van, &other, &names, flag(&flags, "exact").is_none());
    match &j.first {
        Some(f) => println!("sends: part at frame {}: {}", f.frame, f.what),
        None => println!("sends: equal"),
    }
    print!("{}", j.excused_text());
    Ok(())
}

/// [`first`] over the bot connections' entity traffic only (Entities, EntityDestroy, RPCMessage):
/// the conn-scoped sends of a subject.
pub fn first_conn_scoped(store: &Path, out: &Path) -> Result<Judged, String> {
    use rsf_net::MessageType as T;
    let keep = [T::Entities.wire(), T::EntityDestroy.wire(), T::RPCMessage.wire()];
    let only = |cs: Conns| -> Conns { cs.into_iter().map(|c| c.into_iter().filter(|m| keep.contains(&m.ty)).collect()).collect() };
    let (van, names) = vanilla(store)?;
    Ok(diverge(&only(van), &only(ours(&out.join(OURS))?), &names, true))
}
