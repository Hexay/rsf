use rsf_server::users::*;

#[test]
fn order_follows_dotnet_dictionary_slot_reuse() {
    let mut u = ServerUsers::default();
    for id in [1, 2, 3] {
        u.set(id, UserGroup::Banned, "", "", -1);
    }
    u.remove(1);
    u.remove(3);
    u.set(4, UserGroup::Banned, "", "", -1);
    let ids: Vec<u64> = u.all(UserGroup::Banned, 0).map(|x| x.steamid).collect();
    assert_eq!(ids, [2, 4]);
    u.set(5, UserGroup::Banned, "", "", -1);
    let ids: Vec<u64> = u.all(UserGroup::Banned, 0).map(|x| x.steamid).collect();
    assert_eq!(ids, [5, 2, 4]);
}

#[test]
fn expired_entries_vanish_on_get() {
    let mut u = ServerUsers::default();
    u.set(9, UserGroup::Banned, "n", "r", 100);
    assert!(u.is(9, UserGroup::Banned, 100));
    assert!(!u.is(9, UserGroup::Banned, 101));
    assert!(u.get(9, 0).is_none(), "removed, not just hidden");
}
