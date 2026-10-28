//! `capdiff items`: the trajectory of every entity that sent a `PhysImpact` signal (dropped items)
//! — its snapshots, `EntityPosition` updates and signals, in session seconds. Run it on a vanilla
//! capture and on a replay's `life1-ours.jsonl` to compare item physics.

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::names::Names;
use crate::session::Session;

/// `entity → [(t, line)]`; `only`: these entities instead of every one with an impact.
pub fn print(s: &Session, names: &Names, only: &[u64]) {
    let mut lines: BTreeMap<u64, Vec<(f64, String)>> = BTreeMap::new();
    let mut impacted = Vec::new();
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(packet) = &p.packet else { continue };
        let (id, line) = match packet {
            Packet::Entities(e) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                let Some(b) = e.entity.base_entity.as_deref() else { continue };
                let prefab = names.get(n.prefab_id);
                let short = prefab.rsplit('/').next().unwrap_or("");
                (n.uid.0, format!("snapshot {short} pos ({:.3}, {:.3}, {:.3})", b.pos.x, b.pos.y, b.pos.z))
            }
            Packet::EntityPosition(e) => (
                e.id,
                format!(
                    "position ({:.3}, {:.3}, {:.3}) rot ({:.0}, {:.0}, {:.0}) time {:.4}",
                    e.position.x, e.position.y, e.position.z, e.rotation.x, e.rotation.y, e.rotation.z, e.time
                ),
            ),
            Packet::EntityDestroy(d) => (d.id, "destroy".into()),
            Packet::RpcMessage(r) if names.get(r.name_id) == "signalfromserverex" => {
                let (signal, arg) = capdiff::signal_args(&r.args).unwrap_or((-1, "?"));
                if signal == capdiff::PHYS_IMPACT {
                    impacted.push(r.entity);
                }
                (r.entity, format!("signal {signal} \"{arg}\""))
            }
            _ => continue,
        };
        lines.entry(id).or_default().push((p.t, line));
    }
    let wanted: Vec<u64> = if only.is_empty() { impacted } else { only.to_vec() };
    let mut seen = std::collections::HashSet::new();
    for id in wanted.into_iter().filter(|id| seen.insert(*id)) {
        println!("entity {id}");
        let Some(ls) = lines.get(&id) else { continue };
        let t0 = ls[0].0;
        for (t, l) in ls {
            println!("  {t:9.3} +{:6.3} {l}", t - t0);
        }
    }
}
