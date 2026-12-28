//! What the buyer and a bystander hear of a launched drone (vanilla: accept-marketplace-v1).

use rsf_net::Packet;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::harness::packets;
use super::marketplace::{DRONE, Shop};

/// Every snapshot of `prefab` in `got`, with its place in the stream.
fn heard(got: &[Packet], prefab: u32) -> Vec<(usize, ProtoEntity)> {
    let of = |p: &Packet| match p {
        Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.prefab_id == prefab) => Some(e.entity.clone()),
        _ => None,
    };
    got.iter().enumerate().filter_map(|(i, p)| Some((i, of(p)?))).collect()
}

/// One order of A's: what A and B heard within a second.
fn order() -> [Vec<Packet>; 2] {
    let mut s = Shop::new(100);
    let mut cmds = s.buy_heard(1);
    cmds.extend(s.f.wait(1.0));
    [1, 2].map(|c| packets(&cmds, c))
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
