use rsf_server::clocks::spoil::*;
use crate::truth::ItemDefinition;
use std::collections::HashMap;
use bevy_ecs::prelude::*;
use rsf_server::entity::world_item::WorldItem;
use rsf_server::item::Item;

fn food(uid: u64) -> Item {
    Item::new(uid, &ItemDefinition { spoil_hours: Some(48.0), ..Default::default() }, 1, 0)
}

fn left(world: &World, e: Entity) -> f32 {
    world.get::<WorldItem>(e).unwrap().0.instance_data.as_ref().unwrap().data_float
}

#[test]
fn a_world_item_spoils_and_jobs_before_it_exists_wait_for_it() {
    let mut world = World::new();
    let mut pending = HashMap::new();
    let a = world.spawn(WorldItem::new(food(1))).id();
    let mut ix = Index::default();
    spoil(&mut world, &mut pending, &mut ix, &[(1, 0.0), (1, 0.5), (2, 0.25)]);
    assert_eq!(left(&world, a), 172799.5);
    let b = world.spawn(WorldItem::new(food(2))).id();
    spoil(&mut world, &mut pending, &mut ix, &[(2, 0.125)]);
    assert_eq!(left(&world, b), 172800.0 - 0.25 - 0.125);
}
