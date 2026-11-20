use bevy_ecs::prelude::*;
use rsf_proto::generated::global::{ItemContainerId, ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{BaseNetworkable, Entity as ProtoEntity, Item as ProtoItem, ItemContainer, StorageBox};

use crate::entity::{NetId, NetIds};
use crate::persist::spawn_takes;

const TRUTH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947");
const CATCHER: u32 = 3_661_185_369;
const PRODUCER: u32 = 3_154_707_280;
const TREATMENT: u32 = 1_732_020_479;

fn record(uid: u64, prefab: u32, item: Option<u64>) -> ProtoEntity {
    let contents = item.map(|i| ProtoItem { uid: ItemId(i), ..Default::default() }).into_iter().collect();
    ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), group: 0, prefab_id: prefab })),
        storage_box: Some(Box::new(StorageBox {
            contents: Some(Box::new(ItemContainer { uid: ItemContainerId(0), contents, ..Default::default() })),
        })),
        ..Default::default()
    }
}

#[test]
fn a_disk_loads_catcher_spawn_takes_a_uid_between_the_records_item_registers() {
    let prefabs = crate::truth::load(std::path::Path::new(TRUTH)).expect("no truth").prefabs;
    let mut world = World::new();
    world.init_resource::<NetIds>();
    // the loader registers every saved uid first: the item's 5003 is the highest
    world.resource_mut::<NetIds>().register(NetId(5003));
    // an unconditional catcher takes; a conditional WaterProducer doesn't, its item 5003 registers
    let recs = [record(10, CATCHER, None), record(11, PRODUCER, Some(5003)), record(12, TREATMENT, None)];
    for r in &recs {
        let info = prefabs.get(r.base_networkable.as_ref().unwrap().prefab_id).expect("prefab").clone();
        spawn_takes::note(&mut world, r, &info);
    }
    spawn_takes::apply(&mut world, 5000);
    assert_eq!(world.resource::<NetIds>().last(), 5004, "5000 → catcher 5001 → item 5003 → treatment 5004");
}
