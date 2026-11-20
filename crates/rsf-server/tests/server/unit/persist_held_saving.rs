use bevy_ecs::prelude::*;

use rsf_server::entity::{NetId, NetIndex, Networkable};
use rsf_server::item::Item;
use rsf_server::persist::held_saving::*;
use rsf_server::persist::save_list::{SaveList, Unsaved};

fn held_item(world: &mut World, uid: u64, unsaved: bool) -> (Item, Entity) {
    let net = Networkable { id: NetId(uid), prefab_id: 1, group: None, creation_frame: 0 };
    let e = if unsaved { world.spawn((net, Unsaved)).id() } else { world.spawn(net).id() };
    world.resource_mut::<NetIndex>().0.insert(NetId(uid), e);
    let def = crate::truth::ItemDefinition { stackable: 1, ..Default::default() };
    let mut item = Item::new(uid - 1, &def, 1, 0);
    item.held_entity = uid;
    (item, e)
}

#[test]
fn forbidden_held_entities_leave_the_save_list_until_restored() {
    let mut world = World::new();
    world.init_resource::<SaveList>();
    world.init_resource::<NetIndex>();
    let (item, e) = held_item(&mut world, 11, false);
    let (other, never) = held_item(&mut world, 21, true);
    assert!(world.resource::<SaveList>().contains(e));
    forbid(&mut world, [&item, &other]);
    assert!(!world.resource::<SaveList>().contains(e));
    restore(&mut world, &item);
    restore(&mut world, &other);
    assert!(world.resource::<SaveList>().contains(e));
    assert!(!world.resource::<SaveList>().contains(never), "saving off from the start stays off");
}
