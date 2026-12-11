//! A det run's send stream: per connection (ordinal of first appearance), every server→client message
//! in send order with its frame, compared byte for byte. Vanilla's is tap.jsonl's `dir:out` records
//! (`sf` − det.jsonl's start frame); ours' is `sends.jsonl`, written by `run.rs` from each step's
//! commands. Exact means same bytes, same frame, same order: a same-frame swap is a divergence.
//! Only sends that reach a connection count: vanilla's recipient-less writes are dropped.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use rsf_server::net::NetCommand;
use serde_json::{Value, json};

use crate::spawndiff::first::First;

pub const OURS: &str = "sends.jsonl";

#[derive(Debug, Clone, PartialEq)]
struct Msg {
    f: i64,
    ty: u8,
    len: usize,
    h: String,
}

pub struct Writer(BufWriter<std::fs::File>);

impl Writer {
    pub fn create(p: &Path) -> Result<Self, String> {
        Ok(Self(BufWriter::new(std::fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()))?)))
    }

    /// Vanilla frame `f`'s commands (ours' step f+1).
    pub fn step(&mut self, f: i64, cmds: &[NetCommand]) -> Result<(), String> {
        for c in cmds {
            let NetCommand::Send { conn, data, .. } = c else { continue };
            let ord = conn.0.wrapping_sub(rsf_server::determinism::input::CONN_BASE);
            let rec = json!({ "f": f, "c": ord, "ty": data.first().copied().unwrap_or(0), "len": data.len(), "h": hash(data) });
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
        conns[n].push(Msg { f: v["sf"].as_i64().unwrap_or(0) - start, ty, len: raw.len(), h: hash(&raw) });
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
        conns[c].push(Msg { f: v["f"].as_i64().unwrap_or(0), ty, len: v["len"].as_u64().unwrap_or(0) as usize, h: v["h"].as_str().unwrap_or("").to_owned() });
    }
    Ok(conns)
}

pub(super) fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| s.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect()
}

/// The earliest frame where a connection's sends part: bytes, frame or order.
pub fn first(store: &Path, out: &Path) -> Result<Option<First>, String> {
    let (van, names) = vanilla(store)?;
    Ok(diverge(&van, &ours(&out.join(OURS))?, &names))
}

/// [`first`] over the bot connections' entity traffic only (Entities, EntityDestroy, RPCMessage):
/// the conn-scoped sends of a subject. The records carry no entity id, so this is as narrow as
/// sends scope without a tap change.
pub fn first_conn_scoped(store: &Path, out: &Path) -> Result<Option<First>, String> {
    use rsf_net::MessageType as T;
    let keep = [T::Entities.wire(), T::EntityDestroy.wire(), T::RPCMessage.wire()];
    let only = |cs: Conns| -> Conns { cs.into_iter().map(|c| c.into_iter().filter(|m| keep.contains(&m.ty)).collect()).collect() };
    let (van, names) = vanilla(store)?;
    Ok(diverge(&only(van), &only(ours(&out.join(OURS))?), &names))
}

fn diverge(van: &[Vec<Msg>], ours: &[Vec<Msg>], names: &HashMap<u8, String>) -> Option<First> {
    let name = |m: &Msg| format!("{}({}B #{})", names.get(&m.ty).map_or_else(|| m.ty.to_string(), Clone::clone), m.len, &m.h[..6]);
    let mut best: Option<First> = None;
    for c in 0..van.len().max(ours.len()) {
        let (a, b) = (van.get(c).map_or(&[][..], Vec::as_slice), ours.get(c).map_or(&[][..], Vec::as_slice));
        let Some(i) = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)) else { continue };
        let what = match (a.get(i), b.get(i)) {
            (Some(x), Some(y)) if x.f == y.f && b[i..].iter().take_while(|m| m.f == x.f).any(|m| m.h == x.h) => {
                format!("conn {c} send #{i}: out of order in frame {}: vanilla sends {} first, ours {}", x.f, name(x), name(y))
            }
            (Some(x), Some(y)) if x.h == y.h => format!("conn {c} send #{i}: {} at vanilla frame {}, ours {}", name(x), x.f, y.f),
            (Some(x), Some(y)) => format!("conn {c} send #{i}: vanilla {} at {}, ours {} at {}", name(x), x.f, name(y), y.f),
            (Some(x), None) => format!("conn {c} send #{i}: vanilla {} at {}, ours sends no more", name(x), x.f),
            (None, Some(y)) => format!("conn {c} send #{i}: ours {} at {}, vanilla sends no more", name(y), y.f),
            (None, None) => continue,
        };
        let frame = [a.get(i), b.get(i)].into_iter().flatten().map(|m| m.f).min().unwrap_or(0);
        let ctx = |s: &[Msg], who: &str| s.iter().skip(i).take(4).map(|m| format!("{who} f{} {}", m.f, name(m))).collect::<Vec<_>>();
        if best.as_ref().is_none_or(|f| frame < f.frame) {
            best = Some(First { stream: "sends", frame, what, context: [ctx(a, "vanilla"), ctx(b, "ours")].concat() });
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(f: i64, h: &str) -> Msg {
        Msg { f, ty: 149, len: 5, h: format!("{h:0<16}") }
    }

    #[test]
    fn a_same_frame_swap_is_the_first_divergence() {
        let van = vec![vec![m(3, "a"), m(5, "kill"), m(5, "rpc"), m(9, "z")]];
        let ours = vec![vec![m(3, "a"), m(5, "rpc"), m(5, "kill"), m(9, "z")]];
        let Some(f) = diverge(&van, &ours, &HashMap::new()) else { panic!("a swap parts") };
        assert_eq!((f.stream, f.frame), ("sends", 5));
        assert!(f.what.contains("out of order in frame 5"), "{}", f.what);
    }

    #[test]
    fn identical_streams_have_no_divergence_and_a_moved_frame_does() {
        let s = vec![vec![m(1, "a"), m(2, "b")], vec![m(4, "c")]];
        assert!(diverge(&s, &s, &HashMap::new()).is_none());
        let moved = vec![vec![m(1, "a"), m(2, "b")], vec![m(6, "c")]];
        let Some(f) = diverge(&s, &moved, &HashMap::new()) else { panic!("moved") };
        assert_eq!(f.frame, 4);
        assert!(f.what.contains("at vanilla frame 4, ours 6"), "{}", f.what);
    }
}
