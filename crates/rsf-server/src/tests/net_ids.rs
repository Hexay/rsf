//! `NetIds::take_next_as`: a recorded id put back on ours' counter (`entity::id_pins`).

use crate::entity::{NetId, NetIds};

fn taken(n: usize) -> (NetIds, Vec<u64>) {
    let mut ids = NetIds::default();
    let v = (0..n).map(|_| ids.take().0).collect();
    (ids, v)
}

#[test]
fn a_later_id_skips_ahead() {
    let (mut ids, _) = taken(3);
    ids.take_next_as(1040);
    assert_eq!(ids.take().0, 1040);
    assert_eq!(ids.take().0, 1041);
}

#[test]
fn an_earlier_free_id_is_given_and_ours_are_passed_over() {
    let (mut ids, v) = taken(5);
    assert_eq!(v, [1025, 1026, 1027, 1028, 1029]);
    ids.take_next_as(1027);
    // 1027 is ours already: unchanged.
    assert_eq!(ids.take().0, 1030);
    let (mut ids, _) = taken(2);
    ids.take_next_as(1040);
    ids.take();
    ids.take();
    ids.take_next_as(1030);
    assert_eq!(ids.take().0, 1030);
    assert_eq!(ids.take().0, 1031);
    // 1040 and 1041 were taken before: passed over.
    ids.take_next_as(1039);
    assert_eq!([ids.take().0, ids.take().0], [1039, 1042]);
}

#[test]
fn a_registered_id_is_passed_over_after_seal() {
    let (mut ids, _) = taken(1);
    ids.register(NetId(1030));
    ids.seal();
    ids.take_next_as(1028);
    assert_eq!([ids.take().0, ids.take().0, ids.take().0], [1028, 1029, 1031]);
}
