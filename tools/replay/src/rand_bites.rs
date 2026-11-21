//! Animal-on-animal bites no client saw and no probe recorded, from `rand.jsonl`: the victim's
//! `SenseComponent.Hurt` draw (vanilla's `BaseNPC2.Hurt` from a targetable initiator) times the
//! hit; the biter is the animal whose last `gen2_state` before it attacks that victim (`other`);
//! the damage is its species' bite (`animals::species_bite`). ai12-critters: panther 28906 →
//! rabbit 12673, 60 × (1 − critter_protection Bite 0.25) = vanilla's 45.

use std::collections::HashMap;

use crate::animals::{BITE, Bite};
use crate::{clock_ticks, draws};

const HURT_SITE: &str = "SenseComponent.Hurt";
/// The attack state's entry before its hit (panther: 0.61 s).
const ATTACK_LEAD: f64 = 3.0;
/// A bite already pinned on the victim this close to the hurt is that hurt.
const SAME_HIT: f64 = 1.0;

/// Per attacker net id, its last attack entries (`t`, victim), from the `gen2_state` clock.
fn attacks(clocks: &[clock_ticks::Rec]) -> Vec<(f64, u64, u64)> {
    clocks
        .iter()
        .filter(|r| r.clock == "gen2_state" && r.state.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("attack")))
        .filter_map(|r| Some((r.t, r.ent?, r.other?)))
        .collect()
}

/// Bites at or after `origin` (pins' clock) whose biter has a species bite in `bite_of`, minus
/// those `known` already pins (target, time).
pub fn bites(rand: &[draws::Rec], clocks: &[clock_ticks::Rec], origin: f64, bite_of: &HashMap<u64, f32>, known: &[(u64, f64)]) -> Vec<Bite> {
    let attacks = attacks(clocks);
    let mut out = Vec::new();
    for r in rand.iter().filter(|r| r.site == HURT_SITE && r.t >= origin) {
        let Some(victim) = r.ent else { continue };
        let t = r.t - origin;
        if known.iter().any(|&(v, k)| v == victim && (k - t).abs() <= SAME_HIT) {
            continue;
        }
        let biter = attacks.iter().filter(|a| a.2 == victim && a.0 <= r.t && r.t - a.0 <= ATTACK_LEAD).max_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(_, attacker, _)) = biter else { continue };
        let Some(&damage) = bite_of.get(&attacker) else { continue };
        out.push(Bite { t, attacker, target: victim, userid: 0, damage, damage_type: BITE, pos: None, victim: 0 });
    }
    out
}

/// The pinned world's animals with a species bite, by net id (wild Gen2 animals are not saved:
/// the pins place them).
fn bite_of(world: &serde_json::Value) -> HashMap<u64, f32> {
    let entries = world.as_array().into_iter().flatten();
    entries.filter_map(|e| Some((e["uid"].as_u64()?, crate::animals::species_bite(e["path"].as_str()?)?))).collect()
}

/// Adds [`bites`] to `pins["animals"]["bites"]`, kept sorted by time.
pub fn pin(pins: &mut serde_json::Value, rand: &[draws::Rec], clocks: &[clock_ticks::Rec], origin: f64) {
    let bite_of = bite_of(&pins["world"]);
    let Some(list) = pins["animals"]["bites"].as_array_mut() else { return };
    let known: Vec<(u64, f64)> = list.iter().filter_map(|b| Some((b["target"].as_u64()?, b["t"].as_f64()?))).collect();
    let new = bites(rand, clocks, origin, &bite_of, &known);
    if new.is_empty() {
        return;
    }
    tracing::info!("rand bites: {} unseen animal bites from SenseComponent.Hurt draws", new.len());
    list.extend(new.iter().filter_map(|b| serde_json::to_value(b).ok()));
    list.sort_by(|a, b| a["t"].as_f64().unwrap_or(0.0).total_cmp(&b["t"].as_f64().unwrap_or(0.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hurt(t: f64, ent: u64) -> draws::Rec {
        draws::Rec { t, site: HURT_SITE.into(), depth: 0, s0: [0; 4], s1: [0; 4], ent: Some(ent), tag: ent }
    }

    fn state(t: f64, ent: u64, s: &str, other: u64) -> clock_ticks::Rec {
        clock_ticks::Rec { t, clock: "gen2_state".into(), ent: Some(ent), state: Some(s.into()), other: Some(other), ..Default::default() }
    }

    #[test]
    fn pairs_the_hurt_with_the_last_attack_on_it() {
        let clocks = [state(105.0, 7, "charge", 9), state(109.76, 7, "attack", 9), state(109.0, 8, "Attack", 3)];
        let bite_of = HashMap::from([(7, 60.0)]);
        let b = bites(&[hurt(110.37, 9), hurt(110.5, 4), hurt(99.0, 9)], &clocks, 100.0, &bite_of, &[]);
        assert_eq!(b.len(), 1);
        assert_eq!((b[0].attacker, b[0].target, b[0].damage), (7, 9, 60.0));
        assert!((b[0].t - 10.37).abs() < 1e-9);
        assert!(bites(&[hurt(110.37, 9)], &clocks, 100.0, &bite_of, &[(9, 10.0)]).is_empty(), "a pinned bite stands for it");
        assert!(bites(&[hurt(113.0, 9)], &clocks, 100.0, &bite_of, &[]).is_empty(), "attack too long before");
    }
}
