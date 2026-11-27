//! Field-level differences of the handshake messages, the own player's owner snapshots and the
//! loading RPCs. Paths are `<subject>.<flattened field>`; ignore-listed paths compare presence
//! only.

use std::collections::BTreeMap;

use rsf_net::Packet;

use crate::Diff;
use crate::allow::AllowList;
use crate::flatten::{Fields, flatten};
use crate::session::{Pkt, Session};

/// RPCs whose arguments are compared (first occurrence through spawn).
const RPCS: &[&str] = &[
    "startloading",
    "finishloading",
    "forceviewanglesto",
    "onrespawninformation",
    "client_setpetprefabid",
    "receivefogofwarimages",
];

pub fn compare(vanilla: &Session, ours: &Session, allow: &AllowList) -> Vec<Diff> {
    let (a, b) = (subjects(vanilla), subjects(ours));
    let mut out = Vec::new();
    for (subject, va) in &a {
        match b.get(subject) {
            Some(vb) => diff_fields(subject, va, vb, allow, &mut out),
            // A missing RPC is already a `seq missing`.
            None if subject.starts_with("rpc.") => {}
            None => out.push(Diff::new(
                format!("field {subject}"),
                "message missing in ours".into(),
            )),
        }
    }
    for subject in b
        .keys()
        .filter(|s| !a.contains_key(*s) && !s.starts_with("rpc."))
    {
        out.push(Diff::new(
            format!("field {subject}"),
            "message only in ours".into(),
        ));
    }
    out
}

fn diff_fields(subject: &str, a: &Fields, b: &Fields, allow: &AllowList, out: &mut Vec<Diff>) {
    // An ignored value may legitimately be its default, which is absent on the wire.
    for (k, va) in a {
        let path = format!("{subject}.{k}");
        match b.get(k) {
            _ if allow.ignored(&path) => {}
            None => out.push(Diff::new(
                format!("field {path}"),
                format!("missing (vanilla {va})"),
            )),
            Some(vb) if va != vb => out.push(Diff::new(
                format!("field {path}"),
                format!("vanilla {va}, ours {vb}"),
            )),
            Some(_) => {}
        }
    }
    for (k, vb) in b.iter().filter(|(k, _)| !a.contains_key(*k)) {
        let path = format!("{subject}.{k}");
        if !allow.ignored(&path) {
            out.push(Diff::new(
                format!("field {path}"),
                format!("extra (ours {vb})"),
            ));
        }
    }
}

/// Every compared message of a session by subject name.
fn subjects(s: &Session) -> BTreeMap<String, Fields> {
    let through = s.through_spawn();
    let mut m = BTreeMap::new();
    let first = |f: &dyn Fn(&Pkt) -> Option<Fields>| through.iter().find_map(f);
    if let Some(f) = first(&|p| match p.packet(){
        Some(Packet::Approved(a)) => Some(flatten(&a.0)),
        _ => None,
    }) {
        m.insert("approved".into(), f);
    }
    if let Some(f) = first(&|p| match p.packet(){
        Some(Packet::ConsoleReplicatedVars(v)) => {
            Some(v.0.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        }
        _ => None,
    }) {
        m.insert("replicated".into(), f);
    }
    let own = |p: &Pkt| match p.packet(){
        Some(Packet::Entities(e)) if p.label == "out Entities(own)" => Some(flatten(&e.entity)),
        _ => None,
    };
    if let Some(f) = first(&own) {
        m.insert("owner".into(), f);
    }
    let finish = through
        .iter()
        .position(|p| p.label == "out RPCMessage finishloading(own)");
    if let Some(f) = finish.and_then(|i| s.packets[i..].iter().find_map(own)) {
        m.insert("owner_entered".into(), f);
    }
    for name in RPCS {
        let label = format!("out RPCMessage {name}(own)");
        if let Some(f) = first(&|p| match p.packet(){
            Some(Packet::RpcMessage(r)) if p.label == label => {
                let hex: String = r.args.iter().map(|b| format!("{b:02x}")).collect();
                Some(Fields::from([("args".to_owned(), format!("[{hex}]"))]))
            }
            _ => None,
        }) {
            m.insert(format!("rpc.{name}"), f);
        }
    }
    m
}
