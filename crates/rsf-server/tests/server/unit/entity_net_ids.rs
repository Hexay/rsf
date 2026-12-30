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

/// vehicles-ramupdate with PhysX on: ours' item had 34050 before the recorded placement of it came.
#[test]
fn an_issued_id_stays_taken_when_its_reservation_ends() {
    let mut ids = ids_after(2000);
    ids.take_next_as(2002);
    assert_eq!(ids.take().0, 2002);
    ids.take_next_as(2001);
    assert_eq!(ids.take().0, 2001);
    ids.unreserve(NetId(2002));
    assert_eq!(ids.take().0, 2003);
}

/// A save with an entity made aside (the plugins' `CommunityEntity`) puts the counter past `ASIDE`.
#[test]
fn takes_aside_pass_over_ids_a_restored_server_gave() {
    let mut world = bevy_ecs::world::World::new();
    world.insert_resource(ids_after(NetIds::ASIDE + 1));
    let mut given = vec![NetIds::ASIDE + 1];
    given.extend((0..2).map(|_| world.resource_mut::<NetIds>().take().0));
    given.extend((0..2).map(|_| NetIds::aside(&mut world, |w| w.resource_mut::<NetIds>().take().0)));
    given.push(world.resource_mut::<NetIds>().take().0);
    let first = given[0];
    assert_eq!(given, (first..first + 6).collect::<Vec<_>>());
}

/// A vector setting vanilla's counter back (`Network.Net.sv.lastValueGiven`) gets its ids again.
#[test]
fn a_rewind_gives_ids_again() {
    let mut ids = ids_after(2000);
    ids.take();
    ids.rewind(2000);
    assert_eq!(ids.take().0, 2001);
}
