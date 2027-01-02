//! Where a flanking scientist leaves the straight way (`NPCFlankSpot.Find`) against a vanilla fight
//! (data/vectors/server/sci2-hide/flank.json), by bits.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_ai::agent::{Agent, NavPath, Params};
use rsf_ai::math::V3;
use rsf_ai::scientist::flank::{Ways, find, initial_similarity};
use rsf_nav::NavMesh;

use super::scientist_hide::{LIB, NAV, bits, read};

struct Guard<'a>(&'a NavMesh, Agent);

impl Ways for Guard<'_> {
    fn next(&mut self) -> V3 {
        self.1.next_position()
    }
    fn sample(&mut self, p: V3, max: f32) -> Option<V3> {
        self.1.sample(self.0, p, max)
    }
    fn path_to(&mut self, to: V3) -> Option<NavPath> {
        self.1.calculate_path(self.0, to)
    }
    fn path_between(&mut self, from: V3, to: V3) -> Option<NavPath> {
        self.1.calculate_path_between(self.0, from, to)
    }
    fn blocked(&mut self, from: V3, to: V3) -> bool {
        self.1.raycast_between(self.0, from, to).is_some()
    }
}

#[test]
#[ignore = "needs out/det/world and libRustNative.so"]
fn a_flanking_guard_takes_vanillas_way() {
    let nav = NavMesh::load(LIB.as_ref(), NAV.as_ref(), 1).unwrap();
    let entries = read("flank.json");
    assert_eq!(entries.len(), 2);
    for e in &entries {
        let [next, enemy] = ["next", "enemy"].map(|k| bits::<3>(&e[k]).map(f32::from_bits));
        let p = Params { agent_type_radius: 0.5, can_open_doors: true, update_position: true, ..Default::default() };
        let mut g = Guard(&nav, Agent::new(&nav, p, next, bits(&e["rotation"]).map(f32::from_bits)));
        let direct = g.path_to(enemy).unwrap();
        let (to_flank, to_enemy) = find(&mut g, enemy, &direct).expect("no flank");
        assert_eq!(to_flank.destination().map(f32::to_bits), bits(&e["flank"]), "{e}: {:?}", to_flank.destination());
        assert_eq!(to_enemy.destination().map(f32::to_bits), bits(&e["enemy"]), "{e}");
    }
}

#[test]
fn similarity_is_the_share_of_the_shorter_way_walked_together() {
    let way = |xs: &[[f32; 2]]| NavPath { corners: xs.iter().map(|p| [p[0], 0.0, p[1]]).collect(), polys: Vec::new(), complete: true };
    let straight = way(&[[0.0, 0.0], [0.0, 4.0], [0.0, 10.0]]);
    assert_eq!(initial_similarity(&straight, &way(&[[0.0, 0.0], [0.0, 4.0], [20.0, 4.0]])), 0.4);
    assert_eq!(initial_similarity(&straight, &way(&[[0.0, 0.0], [5.0, 4.0], [0.0, 10.0]])), 0.0);
}
