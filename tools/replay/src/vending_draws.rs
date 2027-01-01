//! The draws of `NPCVendingMachine.InstallFromVendingOrders`, which RandTap has no site for, from the recorded states
//! around them. A machine made in the window invokes it once, a second after its ServerInit, right before its first
//! `Refill`, whose jitter is recorded: the install ended in the state that draw began with.

use std::collections::HashMap;

use capdiff::names::Names;
use capdiff::session::Spawn;
use rsf_server::rand::UnityRandom;

use crate::draws::Rec;

/// The machine whose order list is longer than the 7 it sells, every price of it random.
const WATERWELL: &str = "assets/prefabs/deployable/vendingmachine/npcvendingmachines/shopkeeper_vm_invis_waterwell.prefab";
const INSTALL: &str = "NPCVendingMachine.InstallFromVendingOrders";
const REFILL: &str = "DoTick/NPCVendingMachine.Refill";
/// `GetRandomEntries(7)` draws once an entry, `GetRandomPrice` twice.
const INSTALL_DRAWS: usize = 7 + 7 * 2;
/// Farthest the recorded call before it may lie back.
const MAX_GAP: usize = 400;

/// Adds the install's call, tagged with its machine, before each such machine's first `Refill`.
pub fn add_installs(recs: &mut Vec<Rec>, spawns: &[Spawn], names: &Names) {
    let mut made: HashMap<u64, f64> = spawns.iter().filter(|s| !s.load && names.get(s.prefab) == WATERWELL).map(|s| (s.uid, s.t)).collect();
    if made.is_empty() || recs.iter().any(|r| r.site == INSTALL) {
        return;
    }
    let mut found = Vec::new();
    let mut before: Option<&Rec> = None;
    for (i, r) in recs.iter().enumerate().filter(|(_, r)| r.depth == 0) {
        if r.site == REFILL
            && let Some(tag) = r.ent.filter(|e| made.get(e).is_some_and(|&t| r.t > t))
        {
            made.remove(&tag);
            if let Some(s0) = before.and_then(|b| back(b.s1, r.s0, INSTALL_DRAWS)) {
                found.push((i, Rec { site: INSTALL.into(), s0, s1: r.s0, tag, ..r.clone() }));
            }
        }
        before = Some(r);
    }
    found.into_iter().rev().for_each(|(i, r)| recs.insert(i, r));
}

/// The state `n` draws before `to`, on the way there from `from`.
fn back(from: [u32; 4], to: [u32; 4], n: usize) -> Option<[u32; 4]> {
    let mut r = UnityRandom::from_state(from);
    let mut states = vec![from];
    while r.s != to && states.len() <= MAX_GAP {
        r.next_u32();
        states.push(r.s);
    }
    (r.s == to).then_some(())?;
    states.len().checked_sub(n + 1).map(|i| states[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(s: [u32; 4], n: usize) -> [u32; 4] {
        let mut r = UnityRandom::from_state(s);
        (0..n).for_each(|_| _ = r.next_u32());
        r.s
    }

    /// accept-shop-v5's 24130: 22 draws between the recorded calls, one of them not the install's.
    #[test]
    fn a_new_machines_install_ends_where_its_first_refill_draws() {
        let names = Names::from_pairs([(1, WATERWELL.into()), (2, "assets/other.prefab".into())]);
        let sp = |t: f64, uid: u64, prefab: u32, load: bool| Spawn { t, uid, prefab, load, pop: None };
        let spawns = [sp(10.0, 24130, 1, false), sp(1.0, 50, 1, true), sp(10.0, 60, 2, false)];
        let rec = |t: f64, site: &str, ent: u64, s0: [u32; 4]| Rec { t, site: site.into(), depth: 0, s0, s1: after(s0, 1), ent: Some(ent), tag: ent };
        let a = [1, 2, 3, 4];
        let refill = after(a, 1 + 22);
        let mut recs = vec![
            rec(10.9, "DoTick/NPCPlayer.TickMovement", 7, a),
            rec(11.0, REFILL, 24130, refill),
            rec(11.1, REFILL, 50, after(refill, 40)),
            rec(11.2, REFILL, 60, after(refill, 80)),
            rec(12.0, REFILL, 24130, after(refill, 120)),
        ];
        add_installs(&mut recs, &spawns, &names);
        assert_eq!(recs.len(), 6);
        assert_eq!((recs[1].site.as_str(), recs[1].tag, recs[1].s0, recs[1].s1), (INSTALL, 24130, after(a, 2), refill));
    }

    #[test]
    fn too_few_draws_before_the_refill_are_no_install() {
        assert_eq!(back([1, 2, 3, 4], after([1, 2, 3, 4], 20), INSTALL_DRAWS), None);
    }
}
