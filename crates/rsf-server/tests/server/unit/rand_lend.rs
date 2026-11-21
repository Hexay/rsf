use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use bevy_ecs::prelude::World;
use rsf_server::rand::lend::{give_back_detached, lend_detached};
use rsf_server::rand::*;

fn world() -> World {
    let mut w = World::new();
    w.insert_resource(SimStreams::default());
    w.insert_resource(Draws::new(HashMap::new()));
    w.insert_resource(rsf_server::sim::SimTime::default());
    w
}

#[test]
fn a_world_draw_while_the_draws_are_lent_detached_panics() {
    let mut w = world();
    // the first lend moves the resources out, the later ones swap in the poisoned stand-ins
    for round in 0..3 {
        let mut l = lend_detached(&mut w);
        range(&mut l.0, "Lent.Site", 0.0, 1.0);
        let drawn = catch_unwind(AssertUnwindSafe(|| range(&mut w, "World.Site", 0.0, 1.0)));
        assert!(drawn.is_err(), "round {round}: a world draw during the lend must panic");
        give_back_detached(&mut w, l);
        range(&mut w, "World.Site", 0.0, 1.0);
    }
}
