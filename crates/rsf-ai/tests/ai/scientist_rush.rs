//! Where a rushing scientist runs and whom it takes along (`State_ScientistRush`, `NpcPushHelper`), against a
//! vanilla fight (data/vectors/server/sci2-hide/rush.json).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_ai::agent::{Agent, Params};
use rsf_ai::math::V3;
use rsf_ai::scientist::rush::{Ally, PARTNER_RANGE, best_partner, nearest_ground};
use rsf_nav::NavMesh;
use serde_json::Value;

use super::scientist_hide::{LIB, NAV, bits, read};

fn place(v: &Value) -> V3 {
    bits::<3>(v).map(f32::from_bits)
}

#[test]
#[ignore = "needs out/det/world and libRustNative.so"]
fn a_rushing_guard_runs_to_vanillas_spot() {
    let nav = NavMesh::load(LIB.as_ref(), NAV.as_ref(), 1).unwrap();
    let mut known = 0;
    for e in read("rush.json").iter().filter(|e| e["lkp"].is_array()) {
        let p = Params { agent_type_radius: 0.5, update_position: true, ..Default::default() };
        let mut a = Agent::new(&nav, p, place(&e["lkp"]), [0.0, 0.0, 0.0, 1.0]);
        let got = nearest_ground(place(&e["lkp"]), |at, max| a.sample(&nav, at, max));
        assert_eq!(got.map(|p| p.map(f32::to_bits)), Some(bits(&e["destination"])), "{e}");
        known += 1;
    }
    assert_eq!(known, 6);
}

#[test]
fn a_rushing_guard_sends_vanillas_partner() {
    let mut pushes = 0;
    for e in read("rush.json").iter().filter(|e| e["partner"].is_u64()) {
        let allies: Vec<Ally> = e["allies"].as_array().unwrap().iter().map(|a| Ally { id: a["id"].as_u64().unwrap(), position: place(&a["at"]), same_zone: false }).collect();
        assert_eq!(best_partner(place(&e["at"]), &allies, PARTNER_RANGE), e["partner"].as_u64(), "{e}");
        pushes += 1;
    }
    assert_eq!(pushes, 3);
}

#[test]
fn a_partner_of_the_same_zone_goes_first_and_height_counts_six_times() {
    let ally = |id, position, same_zone| Ally { id, position, same_zone };
    let at = [0.0; 3];
    assert_eq!(best_partner(at, &[ally(1, [5.0, 0.0, 0.0], false), ally(2, [30.0, 0.0, 0.0], true)], PARTNER_RANGE), Some(2));
    assert_eq!(best_partner(at, &[ally(1, [1.0, 3.0, 0.0], false), ally(2, [12.0, 0.0, 0.0], false)], PARTNER_RANGE), Some(2));
    assert_eq!(best_partner(at, &[ally(1, [3.0, 8.0, 0.0], true)], PARTNER_RANGE), None);
}
