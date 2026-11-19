use bevy_ecs::prelude::*;

use rsf_server::entity::inventory::PlayerInventory;
use rsf_server::item::removes::*;
use crate::entity::NetIds;

#[test]
fn the_heartbeat_marks_a_removed_items_container_dirty_once() {
    let mut world = World::new();
    let mut ids = NetIds::default();
    let mut inv = PlayerInventory::server_init(&mut ids);
    for c in &mut inv.containers.0 {
        c.dirty = false;
    }
    let p = world.spawn(inv).id();
    queue(&mut world, p, 1);
    let dirty = |w: &World| w.get::<PlayerInventory>(p).unwrap().containers.0.each_ref().map(|c| c.dirty);
    assert_eq!(dirty(&world), [false; 3], "not before the heartbeat");
    heartbeat(&mut world);
    assert_eq!(dirty(&world), [false, true, false]);
    world.get_mut::<PlayerInventory>(p).unwrap().containers.0[1].dirty = false;
    heartbeat(&mut world);
    assert_eq!(dirty(&world), [false; 3], "the queue drained");
}
