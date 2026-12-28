use rsf_server::item::graph::delegates::{Event, Handler};
use rsf_server::item::graph::item_flags::flag;
use rsf_server::item::graph::mods::{ContainerMod, ItemModKind, ModEntry};
use rsf_server::item::graph::*;

fn def(itemid: i32, mods: Vec<ItemModKind>) -> GDef {
    GDef {
        itemid,
        stackable: 100,
        item_type: 1,
        mods: mods.into_iter().map(|kind| ModEntry { object: 0, kind }).collect(),
        ..Default::default()
    }
}

fn container(g: &mut ItemGraph, capacity: i32) -> ContainerRef {
    let c = g.add_container(GContainer { capacity: 2, temperature: 15.0, ..Default::default() });
    g.container_server_initialize(c, None, capacity);
    c
}

fn item(g: &mut ItemGraph, itemid: i32, amount: i32) -> ItemRef {
    g.item_manager_create(itemid, amount, 0, false).unwrap()
}

#[test]
fn set_parent_keeps_a_free_wanted_slot_else_takes_the_first_free_one() {
    let mut g = ItemGraph::default();
    g.defs.insert(1, def(1, vec![]));
    let c = container(&mut g, 3);
    let (a, b) = (item(&mut g, 1, 1), item(&mut g, 1, 1));
    g.item_mut(a).position = 2;
    g.item_set_parent(a, Some(c), 0);
    g.item_mut(b).position = 2;
    g.item_set_parent(b, Some(c), 0);
    assert_eq!((g.item(a).position, g.item(b).position), (2, 0));
    assert_eq!(g.container(c).item_list, vec![a, b]);
    g.item_remove_from_container(a, 0);
    assert_eq!((g.item(a).position, g.item(a).parent), (0, None));
}

#[test]
fn root_container_climbs_through_container_items() {
    let mut g = ItemGraph::default();
    let bag = ContainerMod { capacity: 4, ..Default::default() };
    g.defs.insert(1, def(1, vec![]));
    g.defs.insert(2, def(2, vec![ItemModKind::Container(bag)]));
    g.uids.extend([100, 101, 102, 103]);
    let root = container(&mut g, 6);
    let outer = item(&mut g, 2, 1);
    let inner = item(&mut g, 1, 1);
    let contents = g.item(outer).contents.expect("CreateContents");
    assert_eq!(g.container(contents).uid, 101, "GiveUID after the item's own uid");
    g.item_set_parent(outer, Some(root), 0);
    g.item_set_parent(inner, Some(contents), 0);
    assert_eq!(g.item_root_container(inner), Some(root));
    assert_eq!(g.item_parent_item(inner), Some(outer));
    assert!(g.item_is_child_container(outer, contents));
    assert_eq!(g.container_find_item_by_uid(root, g.item(inner).uid), Some(inner));
}

#[test]
fn rads_sum_amount_times_radioactivity_and_flag_the_parent() {
    let mut g = ItemGraph::default();
    g.defs.insert(1, GDef { base_radioactivity: 0.5, ..def(1, vec![]) });
    g.defs.insert(2, def(2, vec![ItemModKind::ContainerRads(ContainerMod { capacity: 2, ..Default::default() })]));
    g.uids.extend([1, 2, 3]);
    let case = item(&mut g, 2, 1);
    let ore = item(&mut g, 1, 6);
    let c = g.item(case).contents.unwrap();
    assert!(g.has_sub(c, Event::AddedRemoved));
    g.item_set_parent(ore, Some(c), 0);
    assert_eq!(g.item(case).radioactivity, 3.0);
    assert!(g.item_has_flag(case, flag::RADIOACTIVE));
    g.item_remove_from_container(ore, 0);
    assert_eq!(g.item(case).radioactivity, 0.0);
}

#[test]
fn transfer_ownership_skips_mark_dirty_when_amount_runs_out_early() {
    let mut g = ItemGraph::default();
    g.defs.insert(1, GDef { stackable: 1, ..def(1, vec![]) });
    let a = item(&mut g, 1, 1);
    let shares = |n: &[(&str, i32)]| n.iter().map(|&(u, a)| rsf_server::item::Ownership { username: Some(u.into()), reason: Some("r".into()), amount: a }).collect::<Vec<_>>();
    g.item_mut(a).ownership = Some(shares(&[("x", 2), ("y", 3)]));
    g.item_mut(a).dirty = false;
    g.item_transfer_ownership(a, None, 3);
    assert_eq!(g.item(a).ownership, Some(shares(&[("x", 2)])));
    assert!(!g.item(a).dirty, "returned before MarkDirty");
    g.item_transfer_ownership(a, None, 5);
    assert!(g.item(a).dirty);
}

#[test]
fn condition_setter_dirties_only_when_the_ceiling_changes() {
    let mut g = ItemGraph::default();
    g.defs.insert(1, GDef { condition: ConditionDef { enabled: true, max: 100.0, ..Default::default() }, ..def(1, vec![]) });
    let a = item(&mut g, 1, 1);
    assert_eq!((g.item(a).condition, g.item(a).max_condition), (100.0, 100.0));
    g.item_mut(a).dirty = false;
    g.item_set_condition(a, 100.2);
    assert_eq!(g.item(a).condition, 100.0);
    assert!(g.item(a).dirty, "ceil(100.2) = 101 ≠ 100");
    g.item_mut(a).dirty = false;
    g.item_set_condition(a, 99.5);
    assert!(!g.item(a).dirty);
}

#[test]
fn cycle_runs_its_actions_every_time_between_cycles() {
    let mut g = ItemGraph::default();
    let cycle = ItemModKind::Cycle { actions: vec![1], time_between_cycles: 1.0, timer_start: 0.0, only_advance_timer_when_pass: false };
    let switch = ItemModKind::SwitchFlag { flag: flag::IS_ON, state: true };
    g.defs.insert(1, GDef { mods: vec![ModEntry { object: 0, kind: cycle }, ModEntry { object: 1, kind: switch }], ..def(1, vec![]) });
    let a = item(&mut g, 1, 1);
    g.item_on_cycle(a, 0.6);
    assert!(!g.item_is_on(a));
    g.item_on_cycle(a, 0.6);
    assert!(g.item_is_on(a));
}

#[test]
fn remove_fraction_rolls_the_first_remainder_then_carries_it() {
    let mut g = ItemGraph::default();
    g.defs.insert(1, def(1, vec![]));
    let c = container(&mut g, 4);
    let (a, b) = (item(&mut g, 1, 5), item(&mut g, 1, 5));
    g.item_set_parent(a, Some(c), 0);
    g.item_set_parent(b, Some(c), 0);
    g.random.push_back(0.9);
    let mut removed = Vec::new();
    g.container_remove_fraction(c, &mut removed, 0.5, false);
    // b first: 2.5 → 2, roll 0.9 ≥ 0.5 → carry 0.5 + 0.5 = 1.0; a: 2 + (0.5 + 1.0 > 1 → 1) = 3.
    let amounts: Vec<i32> = removed.iter().map(|&r| g.item(r).amount).collect();
    assert_eq!(amounts, vec![2, 3]);
    assert_eq!((g.item(a).amount, g.item(b).amount), (2, 3));
}

#[test]
fn backpack_accepts_only_loose_or_worn() {
    let mut g = ItemGraph::default();
    g.defs.insert(1, def(1, vec![]));
    let c = container(&mut g, 2);
    let bp = item(&mut g, 1, 1);
    let inner = container(&mut g, 2);
    g.subscribe(inner, Event::CanAcceptItem, Handler::AcceptBackpack(bp));
    let x = item(&mut g, 1, 1);
    assert_eq!(g.container_can_accept_item(inner, 0, x, -1, None), container_slots::CanAccept::CanAccept);
    g.item_set_parent(bp, Some(c), 0);
    assert_eq!(g.container_can_accept_item(inner, 0, x, -1, None), container_slots::CanAccept::CannotAccept);
}

#[test]
fn move_to_container_tops_up_the_highest_stack_then_takes_a_free_slot() {
    let mut g = ItemGraph::default();
    g.defs.insert(1, def(1, vec![]));
    let c = container(&mut g, 4);
    let (a, b) = (item(&mut g, 1, 90), item(&mut g, 1, 90));
    g.item_mut(a).position = 1;
    g.item_set_parent(a, Some(c), 0);
    g.item_mut(b).position = 3;
    g.item_set_parent(b, Some(c), 0);
    let x = item(&mut g, 1, 25);
    assert!(g.item_move_to_container(x, c, -1, Default::default()));
    assert_eq!((g.item(a).amount, g.item(b).amount), (100, 100), "slot 3 first, the rest into slot 1");
    assert_eq!(g.item(x).amount, 5);
    assert_eq!((g.item(x).parent, g.item(x).position), (Some(c), 0));
}

#[test]
fn take_fraction_moves_everything_at_full_percent() {
    use rsf_server::loot::dropped_container::{Despawn, DroppedItemContainer};
    let mut g = ItemGraph::default();
    g.defs.insert(1, def(1, vec![]));
    let src = container(&mut g, 3);
    let a = item(&mut g, 1, 7);
    g.item_set_parent(a, Some(src), 0);
    let mut d = DroppedItemContainer { entity: 9, max_item_count: 36, ..Default::default() };
    let despawn = Despawn { itemdespawn: 300.0, quick: 30.0, container_scale: 1.0, container_max_multiplier: 7 };
    d.take_from(&mut g, &[src], 0.0, 55, despawn);
    let inv = d.inventory.unwrap();
    assert_eq!((g.container(inv).uid, g.container(inv).capacity, d.real_capacity), (55, 1, 36));
    assert_eq!(g.container(inv).item_list.iter().map(|&i| g.item(i).amount).sum::<i32>(), 7);
    assert!(g.container(src).item_list.is_empty());
}
