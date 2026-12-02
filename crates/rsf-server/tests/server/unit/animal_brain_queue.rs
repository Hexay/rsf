use bevy_ecs::prelude::*;
use rsf_server::animal::brain::queue::{activate, run_list};
use rsf_server::clocks::pins::FsmOrder;
use rsf_server::entity::{NetId, Networkable};
use rsf_server::gather::pins::SpawnPins;

/// Brains activated in `ids` order, optionally with a recorded `fsm_order`; one RunList's visits.
fn visits(ids: &[u64], order: Option<FsmOrder>) -> Vec<u64> {
    let mut world = World::new();
    let mut pins = SpawnPins::default();
    if let Some(o) = order {
        pins.clocks.fsm_order.insert("default".into(), o);
    }
    world.insert_resource(pins);
    for &id in ids {
        let e = world.spawn(Networkable { id: NetId(id), prefab_id: 0, group: None, creation_frame: 0 }).id();
        activate(&mut world, e, false);
    }
    let mut seen = Vec::new();
    run_list(&mut world, false, |w, e| {
        seen.extend(w.get::<Networkable>(e).map(|n| n.id.0));
        true
    });
    seen
}

#[test]
fn seed_takes_the_recorded_order_and_start() {
    // 99 is unrecorded (after the recorded ones); 13 is vanilla's only
    assert_eq!(visits(&[12, 99, 10, 11], Some(FsmOrder { at: 2, ids: vec![10, 11, 12, 13] })), [12, 99, 10, 11]);
    assert_eq!(visits(&[12, 10, 11], Some(FsmOrder { at: 1, ids: vec![10, 11, 12] })), [11, 12, 10]);
}

#[test]
fn no_record_keeps_activation_order() {
    assert_eq!(visits(&[12, 10, 11], None), [12, 10, 11]);
}
