//! A dropped item with something in it (a backpack): only the disk and whoever picks it up get what is inside.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::v3;
use rsf_proto::generated::protobuf::{Item as ProtoItem, UpdateItem};
use rsf_proto::{Limits, Message};

use super::gather::{Player, player};
use super::harness::*;
use super::persist::restart;
use super::saved::{entities, uid};
use crate::entity::inventory::PlayerInventory;
use crate::entity::save::{SaveInfo, save};
use crate::entity::world_item::{WorldItem, drop};
use crate::entity::{NetId, NetIndex, Networkable, NetworkDirty};
use crate::gather::give::create;
use crate::item::container::Accept;
use crate::item::{Item, ItemContainer, Ownership};
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::Prefabs;

const SCRAP: i32 = -932_201_673;
const INSIDE: (i32, i32) = (SCRAP, 5);
const UPDATE_ITEM: u32 = 3_559_537_971;

fn drop_backpack(p: &mut Player) -> (Entity, u64) {
    let w = p.h.sim.world_mut();
    let mut bag = create(w, SCRAP, 1).unwrap();
    let mut inside = ItemContainer::server_initialize(900_001, 6, 0, 0, Accept::Any);
    inside.insert(create(w, INSIDE.0, INSIDE.1).unwrap()).unwrap();
    bag.contents = Some(Box::new(inside));
    bag.ownership = Some(vec![Ownership { username: Some("a".into()), reason: Some("b".into()), amount: 1 }]);
    let e = drop(w, bag, Vec3::new(p.pos.x + 1.0, p.pos.y + 1.0, p.pos.z)).unwrap();
    (e, w.get::<Networkable>(e).unwrap().id.0)
}

fn in_messages(ps: &[Packet], id: u64) -> Vec<ProtoItem> {
    let sent = entities(ps).into_iter().filter(|m| uid(m) == id);
    sent.filter_map(|m| m.world_item?.item.map(|i| *i)).collect()
}

fn in_rpcs(ps: &[Packet], id: u64) -> Vec<ProtoItem> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.entity == id && r.name_id == UPDATE_ITEM => {
                UpdateItem::decode(&r.args, Limits::NONE).unwrap().item.map(|i| *i)
            }
            _ => None,
        })
        .collect()
}

fn inside(item: &Item) -> Vec<(i32, i32)> {
    item.contents.as_deref().map_or_else(Vec::new, |c| c.items.iter().map(|i| (i.itemid, i.amount)).collect())
}

/// `WorldItem.Save` and `SendItemUpdate`; `Item.Save` writes the owners whatever `bIncludeOwners` says.
#[test]
fn nobody_near_a_dropped_backpack_gets_what_is_inside() {
    let mut p = player();
    let (e, id) = drop_backpack(&mut p);
    let dropped = packets(&p.h.advance(Duration::from_millis(150)), 1);
    let joined = packets(&p.h.join(2, 8), 2);
    p.h.sim.world_mut().entity_mut(e).insert(NetworkDirty);
    let update = packets(&p.h.advance_updates(), 2);
    let mut leaks = Vec::new();
    for (what, items) in [
        ("create", in_messages(&dropped, id)),
        ("UpdateItem", in_rpcs(&dropped, id)),
        ("a stranger's snapshot", in_messages(&joined, id)),
        ("a stranger's update", in_messages(&update, id)),
    ] {
        assert!(!items.is_empty(), "{what}: not sent");
        assert!(items.iter().all(|i| i.itemid == SCRAP && i.ownership.len() == 1), "{what}: {items:?}");
        if items.iter().any(|i| i.contents.is_some()) {
            leaks.push(what);
        }
    }
    assert!(leaks.is_empty(), "contents sent in: {leaks:?}");
}

#[test]
fn the_disk_keeps_what_is_inside_a_dropped_backpack() {
    let mut p = player();
    let (e, id) = drop_backpack(&mut p);
    p.h.advance(Duration::from_millis(150));
    let w = p.h.sim.world();
    let disk = save(w, e, SaveInfo::disk(1.0, 1)).unwrap().world_item.unwrap().item.unwrap();
    assert_eq!(disk.contents.unwrap().contents.iter().map(|i| (i.itemid, i.amount)).collect::<Vec<_>>(), [INSIDE]);
    assert_eq!(disk.ownership.len(), 1);
    let h = restart(w, Content { truth: crate::testing::synthetic_truth(), ..Default::default() });
    let w = h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    assert_eq!(inside(&w.get::<WorldItem>(e).unwrap().0), [INSIDE]);
}

#[test]
fn a_picked_up_backpack_has_everything_inside() {
    let mut p = player();
    let (e, id) = drop_backpack(&mut p);
    p.h.advance(Duration::from_millis(150));
    let item = p.h.sim.world().get::<WorldItem>(e).unwrap().0.uid;
    let pickup = RpcMessage { entity: id, name_id: PICKUP, args: Vec::new() }.encode().unwrap();
    let me = p.h.sim.world().resource::<NetIndex>().0[&NetId(A_ID)];
    // the synthetic prefab has no bounds, and nothing without bounds passes IsVisible; these are the real ones
    let bounds = rsf_physics::vanilla::Bounds { center: v3(0.0, 0.0, 0.0), extents: v3(0.1, 0.1, 0.1) };
    let world_item = p.h.sim.world().get::<Networkable>(e).unwrap().prefab_id;
    p.h.sim.world_mut().resource_mut::<Prefabs>().get_mut(world_item).unwrap().bounds = Some(bounds);
    p.h.send(1, pickup);
    let w = p.h.sim.world();
    assert!(!w.resource::<NetIndex>().0.contains_key(&NetId(id)), "gone from the ground");
    let inv = w.get::<PlayerInventory>(me).unwrap();
    assert_eq!(inside(inv.containers.item(item).expect("picked up")), [INSIDE]);
}
