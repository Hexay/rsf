//! bevy keeps every removed component's entity until `World::clear_trackers`: a running server must not pile them up.

use super::harness::Harness;

#[derive(bevy_ecs::prelude::Component)]
struct Mark;

#[test]
fn removed_components_are_let_go() {
    let mut h = Harness::new();
    for _ in 0..50 {
        let w = h.sim.world_mut();
        let e = w.spawn(Mark).id();
        w.entity_mut(e).remove::<Mark>();
        w.despawn(e);
        h.step(Vec::new());
    }
    let held: usize = h.sim.world().removed_components().iter().map(|(_, m)| m.len()).sum();
    // bevy holds two frames' worth
    assert!(held < 50, "{held} removals held");
}
