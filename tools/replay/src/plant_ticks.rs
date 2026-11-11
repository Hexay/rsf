//! When vanilla's `GrowableEntity.RunUpdate` ran, per plant (rsf_server::farming::pins
//! `plant_ticks`): the save does not carry the invoke's phase. Each run ends in a network update,
//! so a snapshot whose `totalAge` moved since that plant's last one marks a run; the first
//! snapshot a client got is kept with its age (the server compares it with the saved one).

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::plan::Plan;

/// Plant uid (string keys: rsf_server::gather::pins) → `[pins'-clock seconds, totalAge]` of its
/// first snapshot and of each one after a run; `origin` = the clock's zero, unix seconds.
pub fn plant_ticks(plan: &Plan, origin: f64) -> BTreeMap<String, Vec<[f64; 2]>> {
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::Entities(e)) = &p.packet else { continue };
        let (Some(g), Some(n)) = (e.entity.growable_entity.as_ref(), e.entity.base_networkable.as_ref()) else { continue };
        let runs = out.entry(n.uid.0.to_string()).or_default();
        let age = f64::from(g.total_age);
        if runs.last().is_none_or(|l| l[1] != age) {
            runs.push([plan.session.start + p.t - origin, age]);
        }
    }
    out
}
