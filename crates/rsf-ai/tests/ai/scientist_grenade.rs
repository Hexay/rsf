//! A scientist's grenade: the velocity against a vanilla fight's three throws (data/vectors/server/sci2-hide/grenade.json),
//! by bits, and what on its way forbids it.
#![allow(clippy::unwrap_used)]

use rsf_ai::scientist::grenade::{landing_point, lands};

use super::scientist_hide::{bits, read};

#[test]
fn a_guard_throws_as_vanillas_did() {
    let entries = read("grenade.json");
    assert_eq!(entries.len(), 3);
    for e in &entries {
        let [eye, lkp] = ["eye", "lkp"].map(|k| bits::<3>(&e[k]).map(f32::from_bits));
        let (_, velocity) = landing_point(eye, lkp).unwrap();
        assert_eq!(velocity.map(f32::to_bits), bits(&e["velocity"]), "{e}: {velocity:?}");
    }
}

#[test]
fn a_throw_needs_ground_near_its_target_and_none_near_the_thrower() {
    let (eye, lkp) = ([0.0, 1.5, 0.0], [0.0, 0.0, 15.0]);
    let (to, velocity) = landing_point(eye, lkp).unwrap();
    let wall = |z: f32| lands(eye, to, velocity, |from, d, len| (from[2] + d[2] * len >= z).then_some([0.0, 1.0, z]));
    assert!(wall(15.0));
    assert!(wall(11.0), "within 6 m of the target");
    assert!(!wall(9.5), "a wall 6.5 m short of it");
    assert!(!wall(4.0), "a wall before the thrower");
    assert!(!lands(eye, to, velocity, |_, _, _| None), "nothing to land on");
}
