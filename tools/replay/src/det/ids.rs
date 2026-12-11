//! The fed input's ids in ours' terms. det-input.bin is vanilla's client bytes, so its ids are
//! vanilla's; once spawns drift (net ids and uids shift) they name nothing, or the wrong thing, in
//! ours. Each fed message goes through the window replay's `Rewriter`: vanilla's view is tap.jsonl's
//! sends to that connection up to the matching `in` record (same bytes), ours' is ours' sends to the
//! fed connection. Only the input is mapped: sends still compare unmapped (`sends.rs`).

use std::collections::HashMap;
use std::path::Path;

use bytes::Bytes;
use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use rsf_server::determinism::input::CONN_BASE;
use rsf_server::net::{NetCommand, NetEvent};
use serde_json::{Value, json};

use super::sends::unhex;
use crate::rewrite::{Ctx, Rewriter};
use crate::view::View;

pub const REPORT: &str = "det-idmap.json";

enum Rec {
    Out(Vec<u8>),
    In(Vec<u8>),
}

#[derive(Default)]
struct Conn {
    recs: Vec<Rec>,
    at: usize,
    van: View,
    ours: View,
    rw: Rewriter,
    unmatched: usize,
}

pub struct Feed {
    names: Names,
    conns: Vec<Conn>,
}

impl Feed {
    /// Per connection ordinal (first appearance, as `sends.rs`), tap.jsonl's in and out records.
    pub fn load(store: &Path) -> Result<Self, String> {
        let names = Names::load(&format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH)).unwrap_or_default();
        let p = store.join("tap.jsonl");
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let (mut conns, mut ord) = (Vec::<Conn>::new(), HashMap::new());
        for l in text.lines().filter(|l| l.contains("\"conn\"")) {
            let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
            let Some(c) = v["conn"].as_i64() else { continue };
            if v["to"].as_i64() == Some(0) {
                continue;
            }
            let n = *ord.entry(c).or_insert_with(|| {
                conns.push(Conn::default());
                conns.len() - 1
            });
            let Some(raw) = v["raw"].as_str().and_then(unhex) else { continue };
            conns[n].recs.push(if v["dir"] == "out" { Rec::Out(raw) } else { Rec::In(raw) });
        }
        Ok(Self { names, conns })
    }

    pub fn map(&mut self, events: Vec<NetEvent>) -> Vec<NetEvent> {
        events
            .into_iter()
            .map(|e| match e {
                NetEvent::Message { conn, data } => {
                    let data = match self.conns.get_mut(ord(conn.0)) {
                        Some(c) => c.map(data, &self.names),
                        None => data,
                    };
                    NetEvent::Message { conn, data }
                }
                e => e,
            })
            .collect()
    }

    /// Ours' sends of a step, into ours' views.
    pub fn observe(&mut self, cmds: &[NetCommand]) {
        for c in cmds {
            let NetCommand::Send { conn, data, .. } = c else { continue };
            let (Some(cn), Ok(p)) = (self.conns.get_mut(ord(conn.0)), Packet::decode(Direction::ServerToClient, data)) else { continue };
            cn.ours.feed(&p, &self.names);
        }
    }

    pub fn write(&self, out: &Path) -> Result<(), String> {
        let conns: Vec<Value> = self
            .conns
            .iter()
            .map(|c| {
                let mut map: Vec<(u64, u64)> = c.rw.remap.map.iter().map(|(&v, &o)| (v, o)).collect();
                map.sort_unstable();
                json!({ "map": map, "unresolved": c.rw.remap.unresolved, "unmatched_inputs": c.unmatched })
            })
            .collect();
        let p = out.join(REPORT);
        std::fs::write(&p, json!({ "conns": conns }).to_string()).map_err(|e| format!("{}: {e}", p.display()))
    }
}

impl Conn {
    fn map(&mut self, data: Bytes, names: &Names) -> Bytes {
        let Ok(p) = Packet::decode(Direction::ClientToServer, &data) else { return data };
        if let Packet::GiveUserInformation(u) = &p {
            self.van.userid = u.userid;
            self.ours.userid = u.userid;
        }
        self.catch_up(&data, names);
        let cx = Ctx { van: &self.van, ours: &self.ours, names };
        match self.rw.rewrite(&data, Some(&p), &cx) {
            // gotcha: a re-encoded tick is only byte-equal to the client's when no id moved
            Ok(b) if self.rw.remap.map.iter().any(|(v, o)| v != o) => Bytes::from(b),
            _ => data,
        }
    }

    /// Vanilla's sends to the connection before this input, into vanilla's view.
    fn catch_up(&mut self, data: &[u8], names: &Names) {
        let Some(k) = self.recs[self.at..].iter().position(|r| matches!(r, Rec::In(b) if b == data)) else {
            self.unmatched += 1;
            return;
        };
        for r in &self.recs[self.at..self.at + k] {
            if let Rec::Out(b) = r
                && let Ok(p) = Packet::decode(Direction::ServerToClient, b)
            {
                self.van.feed(&p, names);
            }
        }
        self.at += k + 1;
    }
}

fn ord(conn: u64) -> usize {
    conn.wrapping_sub(CONN_BASE) as usize
}
