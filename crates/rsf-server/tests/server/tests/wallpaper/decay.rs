//! `BuildingBlock.OnDecay`: the decay of every entity first, then the paper.

use super::*;
use crate::privilege::decay::DecayState;

#[test]
fn a_blocks_decay_runs_the_base_and_then_takes_exposed_paper_off() {
    let mut s = Scene::new();
    s.put(0);
    s.put(1);
    let e = s.entity();
    s.b.h.advance(Duration::from_millis(500));
    let w = s.b.h.sim.world_mut();
    let now = crate::determinism::start::time(w);
    assert!(w.get::<DecayState>(e).unwrap().last_decay_tick < now);
    loss::on_decay(w, e, 600.0);
    assert_eq!(w.get::<DecayState>(e).unwrap().last_decay_tick, now);
    assert_eq!(s.paper().map(|p| p.health > 0.0), [true, false]);
}
