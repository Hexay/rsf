//! What the recording's random stream says of NPC shops spawned in the window: when each keeper ran `Greeting`
//! (rsf_server `npc::greeting_pins`), and the draws of `InstallFromVendingOrders`, which RandTap doesn't name.

use std::collections::{BTreeMap, HashSet};

use capdiff::session::Spawn;

use crate::draws::Rec;

const GREETING: &str = "DoTick/NPCShopKeeper.Greeting";
const REFILL: &str = "DoTick/NPCVendingMachine.Refill";
const INSTALL: &str = "NPCVendingMachine.InstallFromVendingOrders";

/// Each keeper's `Greeting` runs by net id, seconds after `origin`: every run draws its period.
pub fn greetings(rand: &[Rec], origin: f64) -> BTreeMap<u64, Vec<f64>> {
    let mut out: BTreeMap<u64, Vec<f64>> = BTreeMap::new();
    for r in rand.iter().filter(|r| r.site == GREETING) {
        if let Some(keeper) = r.ent {
            out.entry(keeper).or_default().push(r.t - origin);
        }
    }
    out
}

/// Adds the call each new machine's stock was rolled in. `NPCVendingMachine.ServerInit` starts the roll and then
/// `Refill`, both due 1 s later, so what the stream moved between a machine's first `Refill` and the record before
/// it is the roll. TODO(exact): another unnamed draw in that gap would make the roll start too early.
pub fn add_rolls(rand: &mut Vec<Rec>, spawns: &[Spawn]) {
    let mut new: HashSet<u64> = spawns.iter().filter(|s| !s.load).map(|s| s.uid).collect();
    let mut rolls = Vec::new();
    for (i, pair) in rand.windows(2).enumerate() {
        let [before, refill] = pair else { continue };
        let first = refill.site == REFILL && refill.ent.is_some_and(|m| new.remove(&m));
        if first && before.depth == 0 && before.s1 != refill.s0 {
            rolls.push((i + 1, Rec { site: INSTALL.into(), s0: before.s1, s1: refill.s0, ent: None, tag: 0, ..refill.clone() }));
        }
    }
    for (i, roll) in rolls.into_iter().rev() {
        rand.insert(i, roll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: f64, site: &str, ent: u64, s0: u32, s1: u32) -> Rec {
        Rec { t, site: site.into(), depth: 0, s0: [s0; 4], s1: [s1; 4], ent: Some(ent), tag: ent }
    }

    fn spawn(uid: u64, load: bool) -> Spawn {
        Spawn { t: 1.5, uid, prefab: 1, load, pop: None }
    }

    #[test]
    fn a_new_machines_first_refill_ends_its_roll() {
        let mut rand = vec![
            rec(1.0, REFILL, 5, 1, 2),
            rec(2.0, "DoTick/BaseAnimal.Tick", 6, 2, 3),
            rec(2.0, REFILL, 7, 9, 10),
            rec(3.0, "DoTick/BaseAnimal.Tick", 6, 10, 11),
            rec(4.0, REFILL, 7, 12, 13),
            rec(5.0, REFILL, 5, 14, 15),
        ];
        add_rolls(&mut rand, &[spawn(7, false), spawn(5, true)]);
        let rolls: Vec<_> = rand.iter().enumerate().filter(|(_, r)| r.site == INSTALL).map(|(i, r)| (i, r.s0[0], r.s1[0])).collect();
        assert_eq!(rolls, [(2, 3, 9)]);
    }

    #[test]
    fn a_keepers_greetings_are_its_period_draws() {
        let rand = [rec(11.0, GREETING, 7, 1, 2), rec(12.0, REFILL, 7, 2, 3), rec(16.5, GREETING, 7, 3, 4), rec(17.0, GREETING, 8, 4, 5)];
        assert_eq!(greetings(&rand, 10.0), BTreeMap::from([(7, vec![1.0, 6.5]), (8, vec![7.0])]));
    }
}
