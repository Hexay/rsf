use crate::entity::{NetId, NetIds};

fn ids_after(last: u64) -> NetIds {
    let mut ids = NetIds::default();
    ids.register(NetId(last));
    ids
}

#[test]
fn rebased_takes_pass_over_ids_already_issued() {
    let mut ids = ids_after(2000);
    let later: Vec<u64> = (0..3).map(|_| ids.take().0).collect();
    assert_eq!(later, [2001, 2002, 2003]);
    ids.rebase(2000);
    let contents: Vec<u64> = (0..2).map(|_| ids.take().0).collect();
    ids.restore();
    assert_eq!(contents, [2004, 2005]);
    assert_eq!(ids.take().0, 2006);
}

#[test]
fn rebased_takes_fill_ids_nobody_took() {
    let mut ids = ids_after(2000);
    ids.take_next_as(2004);
    assert_eq!(ids.take().0, 2004);
    ids.rebase(2000);
    let contents: Vec<u64> = (0..4).map(|_| ids.take().0).collect();
    ids.restore();
    assert_eq!(contents, [2001, 2002, 2003, 2005]);
    assert_eq!(ids.take().0, 2006);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "reissued uid 2001")]
fn a_reissue_panics() {
    let mut ids = ids_after(2000);
    ids.take();
    ids.rewind(2000);
    ids.take();
}
