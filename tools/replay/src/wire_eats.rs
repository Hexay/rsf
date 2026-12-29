//! Animals eating corpses (`State_EatFood`: `baseCorpse.Hurt(2.5f)`) read off the wire, for captures
//! without `HitInfo.Init` probes ([`crate::probe_bites::eats`] has them otherwise): each
//! `Client_SetJustAttacked` on a corpse whose next snapshot is lower by exactly 2.5 a hit.

use std::collections::HashMap;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::animals::{Bite, SAME_FRAME};
use crate::plan::{Life, Plan};
use crate::probe_bites::{EAT_DAMAGE, GENERIC};

/// What the wire says of one corpse.
#[derive(Debug, Clone, Copy)]
enum Seen {
    Attacked,
    Snapshot { health: f32, pos: [f32; 3] },
}

#[derive(Default)]
struct Corpse {
    health: Option<f32>,
    hits: Vec<f64>,
}

/// `seen`: (t, corpse, what), in time order; several viewers' copies of one hit share its frame.
fn eats(seen: impl Iterator<Item = (f64, u64, Seen)>) -> Vec<Bite> {
    let mut corpses: HashMap<u64, Corpse> = HashMap::new();
    let mut out = Vec::new();
    for (t, uid, what) in seen {
        let c = corpses.entry(uid).or_default();
        match what {
            Seen::Attacked if c.hits.last().is_none_or(|&h| t - h > SAME_FRAME) => c.hits.push(t),
            Seen::Attacked => {}
            Seen::Snapshot { health, pos } => {
                let hits = std::mem::take(&mut c.hits);
                let eaten = |from: f32| !hits.is_empty() && hits.iter().fold(from, |h, _| h - EAT_DAMAGE) == health;
                if c.health.replace(health).is_some_and(eaten) {
                    let bite = |t| Bite { t, attacker: 0, target: uid, userid: 0, damage: EAT_DAMAGE, damage_type: GENERIC, pos: Some(pos), victim: 0 };
                    out.extend(hits.into_iter().map(bite));
                }
            }
        }
    }
    out
}

/// The eats of one life, on the pins' clock.
pub fn read(plan: &Plan, life: &Life, names: &Names) -> Vec<Bite> {
    let mut corpses = std::collections::HashSet::new();
    let packets = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end);
    let seen = packets.filter_map(|p| {
        let t = p.t - life.finish_loading;
        match p.packet()? {
            Packet::Entities(m) => {
                let n = m.entity.base_networkable.as_deref()?;
                if !names.get(n.prefab_id).ends_with(".corpse.prefab") {
                    return None;
                }
                corpses.insert(n.uid.0);
                let (health, b) = (m.entity.base_combat.as_deref()?.health, m.entity.base_entity.as_deref()?);
                Some((t, n.uid.0, Seen::Snapshot { health, pos: [b.pos.x, b.pos.y, b.pos.z] }))
            }
            Packet::RpcMessage(r) if corpses.contains(&r.entity) && names.get(r.name_id) == "client_setjustattacked" => Some((t, r.entity, Seen::Attacked)),
            _ => None,
        }
    });
    eats(seen).into_iter().filter(|b| b.t >= 0.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(health: f32) -> Seen {
        Seen::Snapshot { health, pos: [1.0, 2.0, 3.0] }
    }

    #[test]
    fn a_corpse_down_by_two_and_a_half_a_hit_was_eaten() {
        let seen = [(1.0, 7, at(100.0)), (2.0, 7, Seen::Attacked), (2.0, 7, Seen::Attacked), (2.01, 7, at(97.5)), (4.0, 7, Seen::Attacked), (6.0, 7, Seen::Attacked), (6.1, 7, at(92.5))];
        let b = eats(seen.into_iter());
        assert_eq!(b.iter().map(|b| (b.t, b.target, b.damage)).collect::<Vec<_>>(), [(2.0, 7, 2.5), (4.0, 7, 2.5), (6.0, 7, 2.5)]);
        assert_eq!(b[0].pos, Some([1.0, 2.0, 3.0]));
    }

    #[test]
    fn other_hits_and_unseen_health_are_no_eats() {
        let gathered = [(1.0, 7, at(100.0)), (2.0, 7, Seen::Attacked), (2.1, 7, at(85.0))];
        let unseen = [(2.0, 7, Seen::Attacked), (2.1, 7, at(97.5))];
        let decayed = [(1.0, 7, at(100.0)), (2.1, 7, at(97.5))];
        for seen in [&gathered[..], &unseen, &decayed] {
            assert!(eats(seen.iter().copied()).is_empty());
        }
    }
}
