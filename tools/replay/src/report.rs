//! The readable report and the client RPC census (what the session asks of a server, by RPC and
//! target prefab, and whether this replay covered it).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use capdiff::names::Names;
use capdiff::session::Session;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::align::LifeReport;
use crate::events::short;

#[derive(Debug, Serialize)]
pub struct Census {
    /// `rpc on target-prefab` → (count, first t).
    pub rpcs: BTreeMap<String, (usize, f64)>,
    pub console: Vec<(f64, String)>,
}

pub fn census(s: &Session, names: &Names) -> Census {
    let mut prefab: HashMap<u64, u32> = HashMap::new();
    let mut rpcs: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut console = Vec::new();
    for p in &s.packets {
        match (p.packet(), p.dir) {
            (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                if let Some(n) = &e.entity.base_networkable {
                    prefab.insert(n.uid.0, n.prefab_id);
                }
            }
            (Some(Packet::RpcMessage(r)), Direction::ClientToServer) => {
                let on = match prefab.get(&r.entity) {
                    _ if Some(r.entity) == s.own_id => "player".to_owned(),
                    Some(&id) => short(&names.get(id)).to_owned(),
                    None => format!("#{}", r.entity),
                };
                let e = rpcs
                    .entry(format!("{} on {on}", names.get(r.name_id)))
                    .or_insert((0, p.t));
                e.0 += 1;
            }
            (Some(Packet::ConsoleCommandC2S(c)), _) => console.push((p.t, c.0.clone())),
            _ => {}
        }
    }
    Census { rpcs, console }
}

fn list(v: &[String]) -> String {
    if v.is_empty() { "-".into() } else { v.join(", ") }
}

pub fn text(r: &LifeReport) -> String {
    let mut s = String::new();
    let w = &mut s;
    _ = writeln!(
        w,
        "== life {} — spawn {:?} yaw {:.1}, vanilla {:.3}..{:.3}s ({})",
        r.life, r.spawn, r.yaw, r.window.0, r.window.1, r.end_reason
    );
    if let Some(k) = &r.kicked {
        _ = writeln!(w, "KICKED: {k}");
    }
    match &r.first_divergence {
        Some(d) => {
            _ = writeln!(w, "FIRST DIVERGENCE: {}", d.what);
            for l in &d.log {
                _ = writeln!(w, "    | {l}");
            }
        }
        None => _ = writeln!(w, "no divergence"),
    }
    let differing = r.actions.iter().filter(|a| a.differs()).count();
    let unmapped = r.actions.iter().filter(|a| a.unmapped.is_some()).count();
    _ = writeln!(
        w,
        "actions: {} replayed, {differing} differ, {unmapped} on unmapped targets (~)",
        r.actions.len()
    );
    for a in &r.actions {
        let same = a.missing.is_empty() && a.extra.is_empty();
        let mark = match (a.unmapped.is_some(), same) {
            (true, _) => "~",
            (false, true) if a.replies.differs() => "c",
            (false, true) => " ",
            (false, false) => "!",
        };
        _ = writeln!(
            w,
            "{mark} #{:<3} {:>8.3}s (ours {:>8.3}s) {}",
            a.n, a.vanilla_t, a.ours_t, a.label
        );
        if let Some(u) = &a.unmapped {
            _ = writeln!(w, "      target unmapped: {u}");
        }
        if !same {
            _ = writeln!(w, "      vanilla: {}", list(&a.vanilla));
            _ = writeln!(w, "      ours:    {}", list(&a.ours));
            _ = writeln!(w, "      missing: {}  extra: {}", list(&a.missing), list(&a.extra));
            for l in a.log.iter().take(8) {
                _ = writeln!(w, "      | {l}");
            }
        }
        if let Some(p) = &a.payload {
            let b = |x: Option<u8>| x.map_or("end".into(), |x| format!("{x:#04x}"));
            _ = writeln!(w, "      payload≠ {} @{} (vanilla {}, ours {}; {}/{} bytes)", p.rpc, p.offset, b(p.vanilla), b(p.ours), p.len.0, p.len.1);
        }
        if a.replies.differs() {
            let r = &a.replies;
            _ = writeln!(w, "      console {}: missing {}  extra {}", r.command.as_deref().unwrap_or("-"), list(&r.missing), list(&r.extra));
        }
        for al in &a.allowed {
            _ = writeln!(w, "      allowed: {al}");
        }
    }
    let replied = r.actions.iter().filter(|a| !a.replies.is_empty()).count();
    if replied > 0 {
        let differ = r.actions.iter().filter(|a| a.replies.differs()).count();
        _ = writeln!(w, "console replies: {replied} actions with replies, {differ} differ (c)");
    }
    let notes = |v: &[(f64, String)]| v.iter().map(|(_, k)| k.trim_start_matches("note.inv ").to_owned()).collect::<Vec<_>>();
    _ = writeln!(w, "note.inv vanilla ({}): {}", r.notes_vanilla.len(), notes(&r.notes_vanilla).join(" | "));
    _ = writeln!(w, "note.inv ours    ({}): {}", r.notes_ours.len(), notes(&r.notes_ours).join(" | "));
    let ts = |v: &[f64]| bursts(v).join(" ");
    _ = writeln!(w, "ForcePosition vanilla ({}): {}", r.forces_vanilla.len(), ts(&r.forces_vanilla));
    _ = writeln!(w, "ForcePosition ours    ({}): {}", r.forces_ours.len(), ts(&r.forces_ours));
    for (id, what) in &r.unresolved {
        _ = writeln!(w, "unresolved vanilla id {id}: {what}");
    }
    for e in &r.errors {
        _ = writeln!(w, "error: {e}");
    }
    s
}

/// Times grouped into bursts (gaps over 0.5 s split): `t` or `t0..t1×n`.
fn bursts(v: &[f64]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] - v[j] <= 0.5 {
            j += 1;
        }
        out.push(if i == j {
            format!("{:.2}", v[i])
        } else {
            format!("{:.2}..{:.2}×{}", v[i], v[j], j - i + 1)
        });
        i = j + 1;
    }
    out
}

pub fn census_text(c: &Census) -> String {
    let mut s = String::from("== client RPCs in the vanilla session (rpc on target: count, first t)\n");
    for (k, (n, t)) in &c.rpcs {
        _ = writeln!(s, "  {k}: {n} (first {t:.1}s)");
    }
    for (t, c) in &c.console {
        _ = writeln!(s, "  console {t:.1}s: {c}");
    }
    s
}
