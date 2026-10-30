//! `capdiff io <capture> [--origin UNIX] [--prefab SUBSTR]`: the IO graph as the capture shows it —
//! each IO entity's snapshots (flags, then per slot `<connected uid>:<slot>` with colour and line
//! point count) when they change, every `EntityFlags` and RPC on them, and the client's wire-tool
//! calls. A snapshot sent to several connections at once prints once.

use std::collections::{HashMap, HashSet};

use rsf_net::tap::Record;
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::{IOEntity, IOEntityIOConnection};

use crate::names::Names;

const WIRE_RPCS: [&str; 6] = [
    "rpc_makeconnection",
    "rpc_wirestarted",
    "rpc_requestclear",
    "rpc_cancelpendingwire",
    "rpc_requestchangecolor",
    "rpc_onwiredisconnected",
];

fn short(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".prefab").unwrap_or(file)
}

fn slots(s: &[IOEntityIOConnection]) -> String {
    s.iter()
        .map(|c| {
            if c.connected_id.0 == 0 {
                "-".to_owned()
            } else {
                format!("{}:{} c{} p{}", c.connected_id.0, c.connected_to_slot, c.colour, c.line_point_list.len())
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn summary(io: &IOEntity, flags: i32) -> String {
    format!("flags {flags:#x} in [{}] out [{}]", slots(&io.inputs), slots(&io.outputs))
}

pub fn print(recs: &[Record], names: &Names, origin: Option<f64>, only: Option<&str>) {
    let t0 = origin.unwrap_or_else(|| recs.first().map_or(0.0, |r| r.t));
    let mut prefab: HashMap<u64, String> = HashMap::new();
    let mut last: HashMap<u64, String> = HashMap::new();
    let mut seen: HashSet<(i64, u64, Vec<u8>)> = HashSet::new();
    let wanted = |p: &str| only.is_none_or(|s| p.contains(s));
    for r in recs {
        let dir = if r.dir == "in" { Direction::ClientToServer } else { Direction::ServerToClient };
        let t = r.t - t0;
        if dir == Direction::ServerToClient && !seen.insert(((t * 100.0) as i64, 0, r.raw.clone())) {
            continue;
        }
        match Packet::decode(dir, &r.raw).ok() {
            Some(Packet::Entities(e)) => {
                let Some(n) = e.entity.base_networkable.as_ref() else { continue };
                let Some(io) = e.entity.io_entity.as_deref() else { continue };
                let p = short(&names.get(n.prefab_id)).to_owned();
                if !wanted(&p) {
                    continue;
                }
                let flags = e.entity.base_entity.as_ref().map_or(0, |b| b.flags);
                let s = summary(io, flags);
                let fresh = !prefab.contains_key(&n.uid.0);
                prefab.insert(n.uid.0, p.clone());
                let same = last.get(&n.uid.0) == Some(&s);
                if same {
                    println!("{t:9.3} snap {} {p} (same)", n.uid.0);
                } else {
                    println!("{t:9.3} snap {} {p}{} {s}", n.uid.0, if fresh { " NEW" } else { "" });
                    last.insert(n.uid.0, s);
                }
            }
            Some(Packet::EntityFlags(f)) if prefab.contains_key(&f.id) => {
                println!("{t:9.3} flags {} {} {:#x}", f.id, prefab[&f.id], f.flags);
            }
            Some(Packet::EntityDestroy(d)) if prefab.contains_key(&d.id) => {
                println!("{t:9.3} destroy {} {}", d.id, prefab[&d.id]);
            }
            Some(Packet::RpcMessage(m)) => {
                let name = names.get(m.name_id);
                let io_target = prefab.get(&m.entity);
                let wire = WIRE_RPCS.contains(&name.to_ascii_lowercase().as_str());
                if io_target.is_some() || wire {
                    let arrow = if dir == Direction::ClientToServer { "c>s" } else { "s>c" };
                    let on = io_target.map_or("", String::as_str);
                    let args: String = m.args.iter().take(48).map(|b| format!("{b:02x}")).collect();
                    println!("{t:9.3} {arrow} {name} on {} {on} (conn {}) {args}", m.entity, r.conn % 100_000);
                }
            }
            _ => {}
        }
    }
}
