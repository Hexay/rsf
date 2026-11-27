use bevy_ecs::prelude::*;
use rsf_server::entity::network::*;

#[test]
fn direct_group_update_lets_the_next_move_reschedule() {
    let mut world = World::new();
    let e = world.spawn_empty().id();
    let at = |w: &World| w.get::<PendingGroupUpdate>(e).and_then(|p| p.at);
    try_schedule_group_update(&mut world.entity_mut(e), 1.0);
    try_schedule_group_update(&mut world.entity_mut(e), 2.0);
    assert_eq!(at(&world), Some(6.0));
    group_update_ran(&mut world, e);
    assert_eq!(at(&world), Some(6.0), "the queued invoke stays");
    try_schedule_group_update(&mut world.entity_mut(e), 3.0);
    assert_eq!(at(&world), Some(8.0));
}
