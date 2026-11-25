use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use rsf_server::clocks::spoil_queue::*;
use rsf_server::entity::world_item::WorldItem;
use rsf_server::item::Item;
use rsf_server::sim::SimTime;
use crate::truth::ItemDefinition;

fn left(world: &World, e: Entity) -> f32 {
    world.get::<WorldItem>(e).unwrap().0.instance_data.as_ref().unwrap().data_float
}

#[test]
fn every_food_item_spoils_each_frame_from_its_first_job() {
    let mut world = World::new();
    let def = ItemDefinition { spoil_hours: Some(48.0), ..Default::default() };
    let a = world.spawn(WorldItem::new(Item::new(1, &def, 1, 0))).id();
    let step =|w: &mut World, t: f32| {
        w.insert_resource(SimTime { now: std::time::Duration::from_secs_f32(t), ..Default::default() });
        run(w, JOBS_PER_FRAME, None);
    };
    step(&mut world, 10.0);
    assert_eq!(left(&world, a), 172800.0);
    step(&mut world, 10.03125);
    step(&mut world, 10.0625);
    assert_eq!(left(&world, a), 172800.0 - 0.0625);
}

#[test]
fn a_pinned_item_holds_its_place_but_runs_no_job() {
    let mut world = World::new();
    let def = ItemDefinition { spoil_hours: Some(48.0), ..Default::default() };
    let a = world.spawn(WorldItem::new(Item::new(1, &def, 1, 0))).id();
    let b = world.spawn(WorldItem::new(Item::new(2, &def, 1, 0))).id();
    let spoil = HashMap::from([("1".to_string(), VecDeque::new())]);
    let alias = HashMap::new();
    for t in [10.0, 10.5, 11.0, 11.5] {
        world.insert_resource(SimTime { now: std::time::Duration::from_secs_f32(t), ..Default::default() });
        run(&mut world, 1, Some(Recorded { spoil: &spoil, alias: &alias }));
    }
    assert_eq!(left(&world, a), 172800.0);
    assert_eq!(left(&world, b), 172800.0 - 1.0, "every other frame");
}

#[test]
fn the_window_runs_round_robin_and_wraps() {
    let mut current = 0;
    assert_eq!(window(&mut current, 15, 7), (0..7).collect::<Vec<_>>());
    assert_eq!(window(&mut current, 15, 7), (7..14).collect::<Vec<_>>());
    assert_eq!(window(&mut current, 15, 7), [14, 0, 1, 2, 3, 4, 5]);
    assert_eq!(window(&mut current, 3, 7), [0, 1, 2], "a shrunk list restarts");
    assert!(window(&mut current, 0, 7).is_empty());
    assert!(window(&mut current, 5, 0).is_empty());
}
