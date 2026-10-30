//! `capdiff spawns <capture> [--origin UNIX] [--prefab SUBSTR]`: every entity of the capture
//! (all connections, each uid once) with its first snapshot's time, prefab, parent and position
//! and its first `EntityDestroy`, interleaved with the admin console commands that make or kill
//! them (`entity.spawn`, `entid`). Children print under their parent's line. For reading what a
//! spawn creates and what dies with it.

use std::collections::{BTreeMap, HashMap};

use rsf_net::tap::Record;
use rsf_net::{Direction, Packet};

use crate::names::Names;

struct Ent {
    t: f64,
    prefab: String,
    parent: Option<(u64, u32)>,
    pos: [f32; 3],
    gone: Option<(f64, u8)>,
    /// Health of each snapshot that changed it.
    hp: Vec<f32>,
}

fn short(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".prefab").unwrap_or(file)
}

pub fn print(recs: &[Record], names: &Names, origin: Option<f64>, only: Option<&str>) {
    let t0 = origin.unwrap_or_else(|| recs.first().map_or(0.0, |r| r.t));
    let mut ents: HashMap<u64, Ent> = HashMap::new();
    let mut lines: BTreeMap<(i64, u64), String> = BTreeMap::new();
    for r in recs {
        let dir = if r.dir == "in" { Direction::ClientToServer } else { Direction::ServerToClient };
        let t = r.t - t0;
        match Packet::decode(dir, &r.raw).ok() {
            Some(Packet::Entities(e)) => {
                let Some(n) = e.entity.base_networkable.as_ref() else { continue };
                if let Some(old) = ents.get_mut(&n.uid.0) {
                    let hp = e.entity.base_combat.as_ref().map(|c| c.health);
                    if old.gone.is_none() && hp.is_some() && hp != old.hp.last().copied() {
                        old.hp.push(hp.unwrap_or_default());
                    }
                    continue;
                }
                let pos = e.entity.base_entity.as_ref().map_or([0.0; 3], |b| [b.pos.x, b.pos.y, b.pos.z]);
                let parent = e.entity.parent.as_ref().filter(|p| p.uid.0 != 0).map(|p| (p.uid.0, p.bone));
                ents.insert(n.uid.0, Ent { t, prefab: short(&names.get(n.prefab_id)).to_owned(), parent, pos, gone: None, hp: e.entity.base_combat.as_ref().map(|c| c.health).into_iter().collect() });
            }
            Some(Packet::EntityDestroy(d)) => {
                if let Some(e) = ents.get_mut(&d.id).filter(|e| e.gone.is_none()) {
                    e.gone = Some((t, d.mode.0));
                }
            }
            Some(Packet::ConsoleCommandC2S(c)) if c.0.starts_with("entity.spawn") || c.0.starts_with("entid") => {
                lines.insert(((t * 1e6) as i64, lines.len() as u64), format!("{t:9.3} console {} (conn {})", c.0, r.conn % 100_000));
            }
            Some(Packet::RpcMessage(m)) if dir == Direction::ClientToServer => {
                if let Some(e) = ents.get(&m.entity).filter(|e| e.gone.is_none()) {
                    let s = format!("{t:9.3} rpc {} on {} {} (conn {})", names.get(m.name_id), m.entity, e.prefab, r.conn % 100_000);
                    lines.insert(((t * 1e6) as i64, lines.len() as u64), s);
                }
            }
            _ => {}
        }
    }
    let wanted = |e: &Ent| only.is_none_or(|s| e.prefab.contains(s));
    let mut kids: HashMap<u64, Vec<u64>> = HashMap::new();
    for (&id, e) in &ents {
        if let Some((p, _)) = e.parent.filter(|(p, _)| ents.contains_key(p)) {
            kids.entry(p).or_default().push(id);
        }
    }
    let line = |id: u64, e: &Ent, indent: &str| {
        let gone = e.gone.map_or("-".to_owned(), |(g, m)| format!("{g:.3} (+{:.3}) mode {m}", g - e.t));
        let parent = e.parent.map_or(String::new(), |(p, b)| format!(" parent {p}/{b}"));
        format!(
            "{:9.3} {indent}{id} {}{parent} pos [{:.2} {:.2} {:.2}] destroyed {gone} hp {:?}",
            e.t, e.prefab, e.pos[0], e.pos[1], e.pos[2], e.hp
        )
    };
    for (&id, e) in &ents {
        let rooted = e.parent.is_some_and(|(p, _)| ents.contains_key(&p));
        let mut children = kids.get(&id).cloned().unwrap_or_default();
        if rooted || !(wanted(e) || children.iter().any(|c| wanted(&ents[c]))) {
            continue;
        }
        children.sort_unstable();
        let mut s = line(id, e, "");
        for c in children {
            s.push('\n');
            s.push_str(&line(c, &ents[&c], "    "));
        }
        lines.insert(((e.t * 1e6) as i64, (1 << 60) + id), s);
    }
    for s in lines.values() {
        println!("{s}");
    }
}
