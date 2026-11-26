//! `capdiff dump`: one session's packets, runs collapsed, with the fields of the messages capdiff
//! compares. For reading a capture, not for gating.

use rsf_net::Packet;

use crate::flatten::flatten;
use crate::session::{Pkt, Session};

pub fn print(s: &Session, limit: usize) {
    println!(
        "session conn {} userid {} own entity {:?}, {} packets",
        s.conn,
        s.userid,
        s.own_id,
        s.packets.len()
    );
    for n in &s.notes {
        println!("note: {n}");
    }
    let mut shown = 0;
    let mut i = 0;
    while i < s.packets.len() && shown < limit {
        let p = &s.packets[i];
        let run = s.packets[i..]
            .iter()
            .take_while(|q| q.label == p.label && !detailed(q))
            .count()
            .max(1);
        let shared = if p.shared { " [shared]" } else { "" };
        println!("{:8.3} {} x{run} len{}{shared}", p.t, p.label, p.len);
        if detailed(p) {
            for line in details(p) {
                println!("           {line}");
            }
        }
        i += run;
        shown += 1;
    }
}

fn detailed(p: &Pkt) -> bool {
    matches!(
        p.packet(),
        Some(
            Packet::Approved(_)
                | Packet::GiveUserInformation(_)
                | Packet::Ready(_)
                | Packet::WorldData(_)
        )
    ) || p.label.starts_with("out Entities")
        || matches!(p.packet(), Some(Packet::EntityDestroy(_) | Packet::Effect(_)))
        || p.label.contains("RPCMessage")
        || matches!(
            p.packet(),
            Some(Packet::ConsoleCommandC2S(_) | Packet::ConsoleCommandS2C(_) | Packet::ConsoleMessage(_))
        )
}

fn details(p: &Pkt) -> Vec<String> {
    let fields = match p.packet(){
        Some(Packet::Approved(a)) => flatten(&a.0),
        Some(Packet::Ready(r)) => flatten(&r.0),
        Some(Packet::EntityDestroy(d)) => return vec![format!("id {}", d.id)],
        Some(Packet::Effect(fx)) => {
            let e = &fx.0;
            return vec![format!(
                "fx {} origin ({}, {}, {}) normal ({}, {}, {}) entity {}",
                e.pooledstringid, e.origin.x, e.origin.y, e.origin.z, e.normal.x, e.normal.y, e.normal.z, e.entity.0
            )];
        }
        Some(Packet::Entities(e)) if p.label.contains("(other)") => {
            let n = e.entity.base_networkable.as_ref();
            let pos = e.entity.base_entity.as_ref().map(|b| (b.pos.x, b.pos.y, b.pos.z));
            let health = e.entity.base_combat.as_ref().map(|c| c.health);
            let flags = e.entity.base_entity.as_ref().map_or(0, |b| b.flags);
            let parent = e.entity.parent.as_ref().map(|p| (p.uid.0, p.bone));
            return vec![format!(
                "id {} prefab {} pos {pos:?} health {health:?} flags {flags:#x} parent {parent:?}",
                n.map_or(0, |n| n.uid.0),
                n.map_or(0, |n| n.prefab_id)
            )];
        }
        Some(Packet::Entities(e)) => {
            let mut f = flatten(&e.entity);
            f.insert("num".into(), e.num.to_string());
            f
        }
        Some(Packet::GiveUserInformation(g)) => {
            let mut g = (**g).clone();
            g.token = Vec::new();
            g.anticheat_token = String::new();
            flatten(&g)
        }
        Some(Packet::WorldData(w)) => {
            let mut cats = std::collections::BTreeMap::<&str, usize>::new();
            for p in &w.0.prefabs {
                *cats.entry(p.category.as_deref().unwrap_or("")).or_default() += 1;
            }
            let paths: Vec<_> = w.0.paths.iter().map(|p| p.name.clone()).collect();
            return vec![format!(
                "status {:?} prefabs {} {cats:?} paths {paths:?}",
                w.0.status,
                w.0.prefabs.len()
            )];
        }
        Some(Packet::RpcMessage(r)) if p.label.contains("updateditemcontainer") => {
            let rd = rsf_net::NetReader::new(&r.args)
                .proto::<rsf_proto::generated::protobuf::UpdateItemContainer>(rsf_proto::Limits::NONE);
            match rd {
                Ok(u) => flatten(&u),
                Err(e) => return vec![format!("entity {} undecoded: {e}", r.entity)],
            }
        }
        Some(Packet::RpcMessage(r)) => {
            let hex: String = r.args.iter().map(|b| format!("{b:02x}")).collect();
            return vec![format!("entity {} args {hex}", r.entity)];
        }
        Some(Packet::ConsoleCommandC2S(c)) => return vec![c.0.clone()],
        Some(Packet::ConsoleCommandS2C(c)) => return vec![c.0.clone()],
        Some(Packet::ConsoleMessage(c)) => return vec![c.0.clone()],
        _ => return Vec::new(),
    };
    fields
        .into_iter()
        .map(|(k, v)| format!("{k} = {v}"))
        .collect()
}
