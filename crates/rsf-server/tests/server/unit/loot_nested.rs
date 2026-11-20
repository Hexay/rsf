use rsf_server::loot::nested::*;
use rsf_server::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::Item;

fn item(uid: u64) -> Item {
    Item::new(uid, &crate::truth::ItemDefinition::default(), 1, 0)
}

#[test]
fn a_nested_change_dirties_the_root_once() {
    let mut root = ItemContainer::server_initialize(1, 4, 0, 0, Accept::Any);
    let mut holder = item(10);
    holder.contents = Some(Box::new(ItemContainer::server_initialize(2, 4, 0, 0, Accept::Any)));
    root.insert(holder).unwrap();
    take_dirty(&mut root);
    assert!(!take_dirty(&mut root));
    container_mut(&mut root, 2).unwrap().insert(item(50)).unwrap();
    assert!(!root.dirty, "only the nested container is marked");
    assert!(take_dirty(&mut root));
    assert!(!take_dirty(&mut root));
    assert_eq!(holder_mut(&mut root, 50).map(|c| c.uid), Some(2));
    assert!(container(&root, 2).is_some() && container(&root, 3).is_none());
}
