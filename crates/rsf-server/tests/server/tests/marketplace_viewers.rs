//! What the buyer and a bystander hear of a launched drone (vanilla: accept-marketplace-v1).

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use serde_json::json;

use super::harness::packets;
use super::marketplace::{DRONE, DRONE_MARKER, Shop};
use crate::children::ChildTemplates;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// Every snapshot of `prefab` in `got`, with its place in the stream.
fn heard(got: &[Packet], prefab: u32) -> Vec<(usize, ProtoEntity)> {
    let of = |p: &Packet| match p {
        Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.prefab_id == prefab) => Some(e.entity.clone()),
        _ => None,
    };
    got.iter().enumerate().filter_map(|(i, p)| Some((i, of(p)?))).collect()
}

fn with_marker() -> Shop {
    let mut s = Shop::new(100);
    let marker = json!({"prefabID": DRONE_MARKER, "parent": 0, "bone": 0, "pos": [0.0, 0.0, 0.0], "rot": [0.0, 0.0, 0.0, 1.0],
        "group": 0, "saved": false, "diesWithRoot": true, "embedded": false, "save": ""});
    let text = json!({"prefabs": [{"prefabID": DRONE, "children": [marker]}]}).to_string();
    let templates = ChildTemplates::from_json(&text, s.w().resource::<Prefabs>()).unwrap();
    s.w().insert_resource(templates);
    s
}

/// One order of A's: what A and B heard within a second.
fn order() -> [Vec<Packet>; 2] {
    let mut s = with_marker();
    let mut cmds = s.buy_heard(1);
    cmds.extend(s.f.wait(1.0));
    [1, 2].map(|c| packets(&cmds, c))
}

#[test]
fn only_the_buyer_hears_of_the_drones_marker() {
    let [buyer, other] = order();
    assert!(heard(&other, DRONE_MARKER).is_empty(), "MapMarkerDeliveryDrone.ShouldNetworkTo");
    let marker = heard(&buyer, DRONE_MARKER);
    assert!(marker[0].1.parent.is_none(), "sent by its own Spawn, parented after");
    assert!(marker[0].0 < heard(&buyer, DRONE)[0].0, "the drone's ServerInit makes it");
    assert!(marker.last().unwrap().1.parent.is_some());
}

/// `OnNetworkGroupChange` moves it though it is a global broadcast, and nothing moves it back.
#[test]
fn the_marker_is_in_its_drones_group() {
    let mut s = with_marker();
    s.buy_heard(1);
    let w = s.w();
    let group = |w: &mut World, prefab: u32| w.query::<&Networkable>().iter(w).find(|n| n.prefab_id == prefab).unwrap().group;
    assert_eq!(group(w, DRONE_MARKER), group(w, DRONE));
}

#[test]
fn a_drones_snapshot_names_the_owner_to_the_owner_alone() {
    let owners = order().map(|got| {
        let first = heard(&got, DRONE).remove(0).1;
        assert_eq!(first.drone.map(|d| d.pitch), Some(0.0), "Drone.Save");
        first.owner_info.map(|o| o.steamid)
    });
    assert_eq!(owners, [Some(7), Some(0)]);
}
