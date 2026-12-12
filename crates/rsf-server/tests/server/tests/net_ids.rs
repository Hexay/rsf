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
fn a_doplace_takes_the_nearest_fresh_pin_of_its_prefab_once() {
    use crate::gather::pins::{SpawnPins, WorldPin};
    let pin = |uid, prefab, x, at: Option<f64>| WorldPin { uid, prefab, pos: [x, 0.0, 0.0], rot: [0.0; 3], at, sink: None, sink_group: vec![], unsaved: false, held: vec![], snapshot: String::new(), children: vec![], population: None, group_spawn: false };
    let mut world = bevy_ecs::world::World::new();
    let (ids, _) = taken(3);
    world.insert_resource(ids);
    let mut pins = SpawnPins::default();
    pins.world = vec![pin(1040, 7, 0.0, Some(1.0)), pin(1050, 7, 0.1, Some(2.0)), pin(1060, 8, 0.0, Some(1.0)), pin(1070, 7, 0.0, None)];
    world.insert_resource(pins);
    let place = |w: &mut bevy_ecs::world::World, x| {
        crate::entity::id_pins::before_place(w, 7, [x, 0.0, 0.0]);
        w.resource_mut::<NetIds>().take().0
    };
    assert_eq!(place(&mut world, 0.01), 1040);
    assert_eq!(place(&mut world, 0.01), 1050, "a taken pin is not matched again");
    assert_eq!(place(&mut world, 0.01), 1051, "no fresh pin left: the counter runs on");
    assert_eq!(place(&mut world, 3.0), 1052, "too far from any pin");
}

#[test]
fn a_registered_id_is_passed_over_after_seal() {
    let (mut ids, _) = taken(1);
    ids.register(NetId(1030));
    ids.seal();
    ids.take_next_as(1028);
    assert_eq!([ids.take().0, ids.take().0, ids.take().0], [1028, 1029, 1031]);
}
