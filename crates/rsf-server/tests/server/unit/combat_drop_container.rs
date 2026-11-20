use bevy_ecs::prelude::*;
use rsf_server::combat::drop_container::*;
use rsf_server::item::container::Accept;
use rsf_server::item::{Item, ItemContainer};

fn container(amounts: &[i32]) -> ItemContainer {
    let mut c = ItemContainer::server_initialize(1, 24, 0, 0, Accept::Any);
    let def = crate::truth::ItemDefinition { stackable: 1000, ..Default::default() };
    c.items = amounts.iter().enumerate().map(|(i, &n)| Item::new(i as u64 + 1, &def, n, 0)).collect();
    c
}

#[test]
fn stacks_come_out_last_to_first_before_the_shuffled_singles() {
    let mut w = World::new();
    w.init_resource::<crate::rand::SimStreams>();
    let out = take_all(&mut w, vec![container(&[5, 1, 7, 1, 1, 9])]);
    let uids: Vec<u64> = out.iter().map(|i| i.uid).collect();
    assert_eq!(uids[..3], [6, 3, 1]);
    let mut singles = uids[3..].to_vec();
    singles.sort();
    assert_eq!(singles, [2, 4, 5]);
}

/// `SeedRandom.Range(ref seed, 0, n)` = `Xorshift(seed) % n`, two per element.
#[test]
fn shuffle_swaps_count_pairs_of_xorshift_picks() {
    let mut list = [0, 1, 2];
    shuffle(&mut list, 1);
    assert_eq!(list, [2, 1, 0]);
}
