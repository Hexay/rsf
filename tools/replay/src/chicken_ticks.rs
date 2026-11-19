//! When vanilla's `FarmableAnimal.TickHappiness` ran, per animal (rsf_server::deployable::farm
//! pins `chicken_ticks`): the save does not carry its 1 s invoke's phase nor the health check's.
//! A tick moves the needs, and every `HealthChangeRate` one heals or hurts, which sends a network
//! update in the tick's frame; the first snapshot a client got is kept too.

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::plan::Plan;

/// Animal uid (string keys) → `[pins'-clock seconds, health, hunger, thirst, love, sunlight]` of
/// its first snapshot and of each one whose values moved; `origin` = the clock's zero, unix seconds.
pub fn chicken_ticks(plan: &Plan, origin: f64) -> BTreeMap<String, Vec<[f64; 6]>> {
    let mut out: BTreeMap<String, Vec<[f64; 6]>> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::Entities(e)) = &p.packet else { continue };
        let (Some(a), Some(n)) = (e.entity.farmable_animal.as_ref(), e.entity.base_networkable.as_ref()) else { continue };
        let health = e.entity.base_combat.as_ref().map_or(-1.0, |c| f64::from(c.health));
        let v = [plan.session.start + p.t - origin, health, f64::from(a.hunger), f64::from(a.thirst), f64::from(a.love), f64::from(a.sunlight)];
        let runs = out.entry(n.uid.0.to_string()).or_default();
        if runs.last().is_none_or(|l| l[1..] != v[1..]) {
            runs.push(v);
        }
    }
    out
}
