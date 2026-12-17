//! A det run's send stream: per connection (ordinal of first appearance), every server→client message
//! in send order with its frame, compared byte for byte. Vanilla's is tap.jsonl's `dir:out` records
//! (`sf` − det.jsonl's start frame); ours' is `sends.jsonl`, written by `run.rs` from each step's
//! commands. Exact means same bytes, same frame, same order: a same-frame swap is a divergence, except
//! across streams inside a connection's join span (`join_span.rs`).
//! Only sends that reach a connection count: vanilla's recipient-less writes are dropped.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use rsf_net::{Direction, Packet};
use rsf_server::net::NetCommand;
use serde_json::{Value, json};

use super::join_span::{self, Fault, Kind};
use crate::spawndiff::first::First;

pub const OURS: &str = "sends.jsonl";

#[derive(Debug, Clone, PartialEq)]
struct Msg {
    f: i64,
    ty: u8,
    len: usize,
    h: String,
    /// RPC name id: the join span's StartLoading / FinishLoading markers.
    rpc: Option<u32>,
    /// Entity id: the join span's stream key.
    ent: Option<u64>,
}

/// `(rpc, ent)` of a send, from its bytes.
fn tag(data: &[u8]) -> (Option<u32>, Option<u64>) {
    match Packet::decode(Direction::ServerToClient, data) {
        Ok(Packet::RpcMessage(r)) => (Some(r.name_id), Some(r.entity)),
        Ok(Packet::Entities(e)) => (None, e.entity.base_networkable.as_ref().map(|n| n.uid.0)),
        Ok(Packet::EntityDestroy(d)) => (None, Some(d.id)),
        Ok(Packet::GroupChange(g)) => (None, Some(g.id)),
        _ => (None, None),
    }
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
            let (rpc, ent) = tag(data);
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
        let (rpc, ent) = tag(&raw);
        conns[n].push(Msg { f: v["sf"].as_i64().unwrap_or(0) - start, ty, len: raw.len(), h: hash(&raw), rpc, ent });
    }
    Ok((conns, names))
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
        conns[c].push(Msg { f: v["f"].as_i64().unwrap_or(0), ty, len: v["len"].as_u64().unwrap_or(0) as usize, h: v["h"].as_str().unwrap_or("").to_owned(), rpc, ent });
    }
    Ok(conns)
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| s.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect()
}

/// The sends stream's first divergence, and how many sends the join-span rule excused.
pub struct Judged {
    pub first: Option<First>,
    pub excused: usize,
}

/// The earliest frame where a connection's sends part: bytes, frame or order.
pub fn first(store: &Path, out: &Path) -> Result<Judged, String> {
    let (van, names) = vanilla(store)?;
    Ok(diverge(&van, &ours(&out.join(OURS))?, &names))
}

/// [`first`] over the bot connections' entity traffic only (Entities, EntityDestroy, RPCMessage):
/// the conn-scoped sends of a subject.
pub fn first_conn_scoped(store: &Path, out: &Path) -> Result<Judged, String> {
    use rsf_net::MessageType as T;
    let keep = [T::Entities.wire(), T::EntityDestroy.wire(), T::RPCMessage.wire()];
    let only = |cs: Conns| -> Conns { cs.into_iter().map(|c| c.into_iter().filter(|m| keep.contains(&m.ty)).collect()).collect() };
    let (van, names) = vanilla(store)?;
    Ok(diverge(&only(van), &only(ours(&out.join(OURS))?), &names))
}

/// One connection's first parting: (frame, what, index for the context).
type Part = (i64, String, usize);

fn diverge(van: &[Vec<Msg>], ours: &[Vec<Msg>], names: &HashMap<u8, String>) -> Judged {
    let name = |m: &Msg| format!("{}({}B #{})", names.get(&m.ty).map_or_else(|| m.ty.to_string(), Clone::clone), m.len, &m.h[..6]);
    let (mut best, mut excused): (Option<First>, usize) = (None, 0);
    for c in 0..van.len().max(ours.len()) {
        let (a, b) = (van.get(c).map_or(&[][..], Vec::as_slice), ours.get(c).map_or(&[][..], Vec::as_slice));
        let (part, n) = conn(c, a, b, &name);
        excused += n;
        let Some((frame, what, i)) = part else { continue };
        let ctx = |s: &[Msg], who: &str| s.iter().skip(i).take(4).map(|m| format!("{who} f{} {}", m.f, name(m))).collect::<Vec<_>>();
        if best.as_ref().is_none_or(|f| frame < f.frame) {
            best = Some(First { stream: "sends", frame, what, context: [ctx(a, "vanilla"), ctx(b, "ours")].concat() });
        }
    }
    Judged { first: best, excused }
}

/// Exact from the start; a first parting inside both sides' join span is judged by `join_span` instead,
/// and exactly again after the span when it passes.
fn conn(c: usize, a: &[Msg], b: &[Msg], name: &dyn Fn(&Msg) -> String) -> (Option<Part>, usize) {
    let first = |from: usize| (from..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i));
    let Some(i) = first(0) else { return (None, 0) };
    let spans = (join_span::span(a, |m| m.rpc), join_span::span(b, |m| m.rpc));
    let (Some(sa), Some(sb)) = spans else { return (Some(exact(c, a, b, i, name)), 0) };
    if i < sa.0 || sa.0 != sb.0 || i >= sa.1.max(sb.1) {
        return (Some(exact(c, a, b, i, name)), 0);
    }
    match join_span::judge(&a[sa.0..sa.1], &b[sb.0..sb.1], |m| m.ent) {
        Ok(n) => (first(sa.1).map(|j| exact(c, a, b, j, name)), n),
        Err(f) => (Some(fault(c, &a[sa.0..sa.1], &b[sb.0..sb.1], sa.0, &f, name)), 0),
    }
}

fn exact(c: usize, a: &[Msg], b: &[Msg], i: usize, name: &dyn Fn(&Msg) -> String) -> Part {
    let what = match (a.get(i), b.get(i)) {
        (Some(x), Some(y)) if x.f == y.f && b[i..].iter().take_while(|m| m.f == x.f).any(|m| m.h == x.h) => {
            format!("conn {c} send #{i}: out of order in frame {}: vanilla sends {} first, ours {}", x.f, name(x), name(y))
        }
        (Some(x), Some(y)) if x.h == y.h => format!("conn {c} send #{i}: {} at vanilla frame {}, ours {}", name(x), x.f, y.f),
        (Some(x), Some(y)) => format!("conn {c} send #{i}: vanilla {} at {}, ours {} at {}", name(x), x.f, name(y), y.f),
        (Some(x), None) => format!("conn {c} send #{i}: vanilla {} at {}, ours sends no more", name(x), x.f),
        (None, Some(y)) => format!("conn {c} send #{i}: ours {} at {}, vanilla sends no more", name(y), y.f),
        (None, None) => unreachable!("a parting index has a send on one side"),
    };
    let frame = [a.get(i), b.get(i)].into_iter().flatten().map(|m| m.f).min().unwrap_or(0);
    (frame, what, i)
}

fn fault(c: usize, a: &[Msg], b: &[Msg], from: usize, f: &Fault, name: &dyn Fn(&Msg) -> String) -> Part {
    let (x, y) = (f.van.map(|i| &a[i]), f.ours.map(|i| &b[i]));
    let side = |m: Option<&Msg>| m.map_or_else(|| "none".to_owned(), |m| format!("{} at {}", name(m), m.f));
    let kind = match f.kind {
        Kind::Missing => "missing in ours",
        Kind::Extra => "extra in ours",
        Kind::OutOfOrder => "out of order",
    };
    let stream = f.stream.map_or_else(|| "main".to_owned(), |e| format!("entity {e}"));
    let what = format!("conn {c} join span, stream {stream}: {kind}: vanilla {}, ours {}", side(x), side(y));
    let frame = [x, y].into_iter().flatten().map(|m| m.f).min().unwrap_or(0);
    (frame, what, from + f.van.or(f.ours).unwrap_or(0))
}

#[cfg(test)]
#[path = "sends_tests.rs"]
mod tests;
