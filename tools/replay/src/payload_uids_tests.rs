use super::*;

/// One container `cuid` holding `(uid, itemid, slot)` items.
fn update(cuid: u64, items: &[(u64, i32, i32)]) -> Vec<u8> {
    let mut c = ItemContainer::default();
    c.uid.0 = cuid;
    for &(uid, itemid, slot) in items {
        let mut it = Item { itemid, slot, amount: 5, ..Default::default() };
        it.uid.0 = uid;
        it.held_entity.0 = 5;
        c.contents.push(it);
    }
    UpdateItemContainer { r#type: 1, container: vec![c] }.to_bytes().unwrap_or_default()
}

fn same(u: &mut Uids, van: &[u8], ours: &[u8]) -> bool {
    u.rewrite("updateditemcontainer", van, ours).as_deref() == Some(ours)
}

fn item(itemid: i32, uid: u64, held: u64) -> Item {
    let mut i = Item { itemid, ..Default::default() };
    (i.uid.0, i.held_entity.0) = (uid, held);
    i
}

/// `(itemid, uid, held)` of a one-item container, through `updateditemcontainer`.
fn held(u: &mut Uids, van: (i32, u64, u64), ours: (i32, u64, u64)) -> bool {
    let args = |(itemid, uid, held)| {
        let mut c = ItemContainer { contents: vec![item(itemid, uid, held)], ..Default::default() };
        c.uid.0 = 40;
        UpdateItemContainer { r#type: 1, container: vec![c] }.to_bytes().unwrap_or_default()
    };
    same(u, &args(van), &args(ours))
}

/// `updateloot` of `entity`, item source `item`, one container `cuid` of `(uid, itemid, slot)` items.
fn loot(entity: u64, item: u64, cuid: u64, items: &[(u64, i32, i32)]) -> Vec<u8> {
    let container = UpdateItemContainer::decode(&update(cuid, items), Limits::NONE).unwrap_or_default().container;
    let mut m = PlayerUpdateLoot { containers: container, ..Default::default() };
    (m.entity_id.0, m.item_id.0) = (entity, item);
    m.to_bytes().unwrap_or_default()
}

fn same_loot(u: &mut Uids, van: &[u8], ours: &[u8]) -> bool {
    u.rewrite("updateloot", van, ours).as_deref() == Some(ours)
}

#[test]
fn a_raw_item_uid_is_mapped_at_its_offset() {
    let mut remap = Remap::default();
    remap.map.insert(9, 11);
    remap.uids.insert(9);
    let mut u = Uids::new(&remap);
    let slot_then = |uid: u64| [&9i32.to_le_bytes()[..], &uid.to_le_bytes()].concat();
    assert_eq!(u.rewrite("setactivebeltslot", &slot_then(9), &[]), Some(slot_then(11)));
    assert_eq!(u.rewrite("setclientplayer", &9u64.to_le_bytes(), &[]), Some(11u64.to_le_bytes().to_vec()));
}

#[test]
fn a_small_container_uid_and_its_items_are_mapped_field_by_field() {
    let args = update(5, &[(9, 7, 0)]);
    let mut remap = Remap::default();
    remap.map.extend([(5, 300), (9, 11)]);
    remap.uids.extend([5, 9]);
    let mut u = Uids::new(&remap);
    let out = u.rewrite("updateditemcontainer", &args, &[]).and_then(|b| UpdateItemContainer::decode(&b, Limits::NONE).ok());
    let got = out.as_ref().and_then(|u| u.container.first()).map(|c| (c.uid.0, c.contents.first().map(|i| (i.uid.0, i.amount, i.held_entity.0))));
    assert_eq!(got, Some((300, Some((11, 5, 5)))), "amount 5 and net id 5 are not uid 5");
    assert_eq!(u.rewrite("other", &args, &args), None);
}

#[test]
fn server_created_uids_that_pair_one_to_one_are_equal() {
    let remap = Remap::default();
    let mut u = Uids::new(&remap);
    assert!(same(&mut u, &update(40, &[(41, 7, 0), (42, 8, 1)]), &update(70, &[(71, 7, 0), (72, 8, 1)])));
    assert!(same(&mut u, &update(40, &[(42, 8, 0)]), &update(70, &[(72, 8, 0)])), "a moved item keeps its pair");
}

#[test]
fn a_wrong_item_in_the_right_slot_differs() {
    let remap = Remap::default();
    let mut u = Uids::new(&remap);
    assert!(!same(&mut u, &update(40, &[(41, 7, 0)]), &update(70, &[(71, 9, 0)])));
    assert_eq!(u.uid(41), 41, "never paired");
}

#[test]
fn a_pairing_that_breaks_the_bijection_differs() {
    let remap = Remap::default();
    let mut u = Uids::new(&remap);
    assert!(same(&mut u, &update(40, &[(41, 7, 0)]), &update(70, &[(71, 7, 0)])));
    assert!(!same(&mut u, &update(40, &[(41, 7, 0)]), &update(70, &[(73, 7, 0)])), "vanilla 41 is ours' 71, not 73");
    assert!(!same(&mut u, &update(40, &[(43, 7, 0)]), &update(70, &[(71, 7, 0)])), "ours' 71 is vanilla 41's");
    assert!(!same(&mut u, &update(40, &[(71, 7, 0)]), &update(70, &[(71, 7, 0)])), "equal bytes, but 71 is vanilla 41's");
}

#[test]
fn a_held_id_in_step_with_its_paired_item_is_equal() {
    let remap = Remap::default();
    assert!(held(&mut Uids::new(&remap), (7, 100, 103), (7, 200, 203)));
    assert!(held(&mut Uids::new(&remap), (7, 100, 98), (7, 200, 198)), "taken before the item's");
    let args = |uid, held| item(7, uid, held).to_bytes().unwrap_or_default();
    assert_eq!(Uids::new(&remap).rewrite("updateitem", &args(100, 103), &args(200, 203)), Some(args(200, 203)));
}

#[test]
fn a_held_id_out_of_step_or_absent_on_one_side_differs() {
    let remap = Remap::default();
    assert!(!held(&mut Uids::new(&remap), (7, 100, 103), (7, 200, 204)), "another offset");
    assert!(!held(&mut Uids::new(&remap), (7, 100, 0), (7, 200, 100)), "absent in vanilla, same offset");
    assert!(!held(&mut Uids::new(&remap), (7, 200, 100), (7, 100, 0)), "absent in ours, same offset");
    assert!(!held(&mut Uids::new(&remap), (7, 100, 103), (7, 200, 0)));
    assert!(held(&mut Uids::new(&remap), (7, 100, 0), (7, 200, 0)));
}

#[test]
fn a_held_id_of_an_unpaired_item_differs() {
    let remap = Remap::default();
    let mut u = Uids::new(&remap);
    assert!(held(&mut u, (7, 100, 103), (7, 200, 203)));
    let twice = u.held(&item(7, 100, 103), Some(&item(7, 300, 303)));
    assert_eq!(twice, 103, "vanilla 100 is ours' 200, not 300");
    let mut u = Uids::new(&remap);
    assert!(!held(&mut u, (7, 100, 103), (9, 200, 203)));
    assert_eq!(u.held(&item(7, 100, 103), Some(&item(9, 200, 203))), 103, "a wrong item in the right slot");
}

#[test]
fn a_settled_pair_decides_a_held_id() {
    let mut remap = Remap::default();
    remap.map.insert(103, 250);
    assert!(!held(&mut Uids::new(&remap), (7, 100, 103), (7, 200, 203)), "vanilla 103 is ours' 250");
    assert!(held(&mut Uids::new(&remap), (7, 100, 103), (7, 200, 250)));
    let mut remap = Remap::default();
    remap.map.insert(150, 203);
    assert!(!held(&mut Uids::new(&remap), (7, 100, 103), (7, 200, 203)), "ours' 203 is vanilla 150");
}

#[test]
fn loot_uids_pair_like_a_container_updates() {
    let remap = Remap::default();
    let mut u = Uids::new(&remap);
    assert!(same_loot(&mut u, &loot(3, 0, 40, &[(41, 7, 0)]), &loot(3, 0, 70, &[(71, 7, 0)])));
    assert!(same(&mut u, &update(40, &[(41, 7, 1)]), &update(70, &[(71, 7, 1)])), "one set of pairs for all messages");
    assert!(same_loot(&mut u, &loot(0, 41, 42, &[]), &loot(0, 71, 72, &[])), "an item as the source");
}

#[test]
fn loot_with_a_wrong_or_twice_paired_uid_differs() {
    let remap = Remap::default();
    let mut u = Uids::new(&remap);
    assert!(!same_loot(&mut u, &loot(3, 0, 40, &[(41, 7, 0)]), &loot(3, 0, 70, &[(71, 9, 0)])), "a wrong item in the right slot");
    assert!(same_loot(&mut u, &loot(3, 0, 40, &[(41, 7, 0)]), &loot(3, 0, 70, &[(71, 7, 0)])));
    assert!(!same_loot(&mut u, &loot(3, 0, 40, &[(41, 7, 0)]), &loot(3, 0, 70, &[(73, 7, 0)])), "vanilla 41 is ours' 71");
    assert!(!same_loot(&mut u, &loot(3, 0, 44, &[]), &loot(3, 0, 70, &[])), "ours' container 70 is vanilla 40's");
    assert!(!same_loot(&mut u, &loot(0, 45, 40, &[]), &loot(0, 75, 70, &[])), "a source item no message showed");
}

#[test]
fn a_loot_entity_id_is_as_strict_as_the_byte_rewrite() {
    let mut remap = Remap::default();
    remap.map.extend([(3, 4), (700_000, 900_000)]);
    let mut u = Uids::new(&remap);
    assert!(!same_loot(&mut u, &loot(3, 0, 40, &[]), &loot(4, 0, 70, &[])), "under its 2^16 floor");
    assert!(same_loot(&mut u, &loot(700_000, 0, 40, &[]), &loot(900_000, 0, 70, &[])));
    assert!(!same_loot(&mut u, &loot(700_001, 0, 40, &[]), &loot(900_001, 0, 70, &[])));
    let args = [loot(3, 0, 40, &[]), vec![0xf8, 0x7f, 1]].concat();
    assert_eq!(u.rewrite("updateloot", &args, &args), None, "an unknown field doesn't round-trip");
}
