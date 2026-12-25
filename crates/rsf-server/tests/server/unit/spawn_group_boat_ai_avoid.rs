use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::shape::{Collider, Geom};

use crate::entity::Transform;
use crate::physics::Physics;
use crate::spawn_group::boat_ai::avoid::avoid_obstacles;
use crate::spawn_group::boat_ai::{Brain, context};
use crate::truth::npc_fields::BoatAiFields;

/// `UseGlobal` with `Physics.queriesHitTriggers`; ProcessHits drops the Trigger layer's alone.
#[test]
fn a_feeler_hits_triggers_of_every_layer_but_trigger() {
    let mut w = World::new();
    w.init_resource::<crate::sim::SimTime>();
    w.init_resource::<crate::rand::SimStreams>();
    let ph = Physics::empty();
    let dirs = context::directions();
    for (dir, layer) in [(dirs[0], layer::VEHICLE_DETAILED), (dirs[4], layer::TRIGGER)] {
        ph.world.add_trigger(Collider { geom: Geom::Sphere { center: dir * 20.0, radius: 1.0 }, layer, owner: 0, px: None });
    }
    w.insert_resource(ph);
    let boat = w.spawn(Transform::default()).id();
    let ai = w.spawn(Transform::default()).id();
    let fields = BoatAiFields { auto_pursue: false, think_time: 1.0, search_range: 100.0, awareness_distance: 100.0 };
    let mut b = Brain::new(ai, fields);
    b.avoidance = -10.0;
    avoid_obstacles(&mut w, boat, &mut b);
    assert!(b.feelers[0].is_some_and(|d| (d - 19.0).abs() < 1e-3), "{:?}", b.feelers);
    assert!(b.feelers[1..].iter().all(Option::is_none), "{:?}", b.feelers);
}
