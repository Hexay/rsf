#[test]
fn list_hash_set_remove_moves_the_last_into_the_hole() {
    let mut v = vec![1, 2, 3, 4];
    rsf_server::entity::groups::list_hash_set_remove(&mut v, 2);
    assert_eq!(v, [1, 4, 3]);
    rsf_server::entity::groups::list_hash_set_remove(&mut v, 9);
    assert_eq!(v, [1, 4, 3]);
}

#[test]
fn seed_order_puts_recorded_members_first_and_skips_absent_ones() {
    use rsf_server::entity::NetId;
    let mut g = rsf_server::entity::groups::Groups::default();
    for i in 1..=4 {
        g.join(7, NetId(i));
    }
    assert_eq!(g.seed_order(7, &[NetId(3), NetId(9), NetId(1)]), (1, 2));
    assert_eq!(g.members(7), [NetId(3), NetId(1), NetId(2), NetId(4)]);
    assert_eq!(g.seed_order(8, &[NetId(5)]), (1, 0));
    assert!(g.members(8).is_empty());
}
