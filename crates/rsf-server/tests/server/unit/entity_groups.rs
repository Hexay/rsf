#[test]
fn list_hash_set_remove_moves_the_last_into_the_hole() {
    let mut v = vec![1, 2, 3, 4];
    rsf_server::entity::groups::list_hash_set_remove(&mut v, 2);
    assert_eq!(v, [1, 4, 3]);
    rsf_server::entity::groups::list_hash_set_remove(&mut v, 9);
    assert_eq!(v, [1, 4, 3]);
}
