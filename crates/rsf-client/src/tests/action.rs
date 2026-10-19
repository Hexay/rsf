use rsf_net::{NetReader, Packet, RpcMessage, Vector3};
use rsf_proto::generated::global::{ItemContainerId, ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    Item, ItemContainer, PlayerAttack, PlayerUpdateLoot, UpdateItemContainer,
};
use rsf_proto::{Limits, Message};

use super::*;
use crate::attack::{MeleeHit, player_attack};
use crate::inventory::ids as inv_ids;
use crate::state::{PlayerState, ids as state_ids};
use crate::world::CachedEntity;

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3 { x, y, z }
}

fn close(a: &Vector3, b: &Vector3) -> bool {
    (a.x - b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5 && (a.z - b.z).abs() < 1e-5
}

#[test]
fn pending_fire_primary_rides_one_tick() {
    let mut p = Pending::default();
    p.press(buttons::FIRE_PRIMARY);
    p.after_tick.push(vec![1, 2]);
    assert_eq!(
        p.tick_buttons(buttons::FORWARD),
        buttons::FORWARD | buttons::FIRE_PRIMARY
    );
    assert_eq!(p.take_after_tick(), [vec![1, 2]]);
    assert_eq!(p.tick_buttons(buttons::FORWARD), buttons::FORWARD);
    assert!(p.take_after_tick().is_empty());
}

#[test]
fn attack_hit_is_in_the_targets_local_space() {
    let tree = CachedEntity {
        id: 42,
        pos: v(10.0, 0.0, 0.0),
        rot: v(0.0, 90.0, 0.0),
        ..CachedEntity::default()
    };
    let hit = MeleeHit {
        target: 42,
        start: v(10.0, 1.5, 2.0),
        end: v(10.0, 1.0, 1.0),
        normal: v(0.0, 0.0, 1.0),
        material: crate::gather::ids::WOOD,
    };
    let bytes = player_attack(&hit, Some(&tree)).to_bytes().unwrap();
    let a = *PlayerAttack::decode(&bytes, Limits::NONE)
        .unwrap()
        .attack
        .unwrap();
    assert_eq!(a.hit_id, NetworkableId(42));
    assert_eq!(a.hit_material_id, crate::gather::ids::WOOD);
    assert!(close(&a.hit_position_world, &hit.end));
    assert!(close(&a.hit_position_local, &v(-1.0, 1.0, 0.0)));
    assert!(close(&a.hit_normal_local, &v(-1.0, 0.0, 0.0)));

    let world = player_attack(&MeleeHit { target: 0, ..hit.clone() }, None);
    let a = world.attack.unwrap();
    assert!(close(&a.hit_position_local, &hit.end));
    assert!(close(&a.hit_normal_local, &hit.normal));
}

/// As rsf-server's `rpc_inventory::move_item` / `loot::panel::move_from_loot` read it.
#[test]
fn move_item_args_match_the_server_layout() {
    let args = move_item_args(0x0102_0304_0506_0708, 99, -1, 7);
    let mut r = NetReader::new(&args);
    assert_eq!(r.u64().unwrap(), 0x0102_0304_0506_0708);
    assert_eq!(r.u64().unwrap(), 99);
    assert_eq!(r.i8().unwrap(), -1);
    assert_eq!(r.u32().unwrap(), 7);
    assert_eq!(r.i32().unwrap(), 0);
    assert_eq!(r.remaining(), 0);
}

/// As rsf-server's `rpc_inventory::item_cmd` reads it.
#[test]
fn drop_args_match_the_server_layout() {
    let args = drop_args(77, 3);
    let mut r = NetReader::new(&args);
    assert_eq!(r.u64().unwrap(), 77);
    assert_eq!(r.string().unwrap(), "drop");
    assert!(r.remaining() >= 4);
    assert_eq!(r.i32().unwrap(), 3);
    assert_eq!(r.remaining(), 0);
}

fn rpc(entity: u64, name_id: u32, args: Vec<u8>) -> Packet {
    Packet::RpcMessage(Box::new(RpcMessage {
        entity,
        name_id,
        args,
    }))
}

fn own() -> CachedEntity {
    CachedEntity {
        id: 5,
        ..CachedEntity::default()
    }
}

#[test]
fn player_state_tracks_the_loot_session() {
    let mut s = PlayerState::default();
    let open = PlayerUpdateLoot {
        entity_id: NetworkableId(42),
        containers: vec![ItemContainer {
            uid: ItemContainerId(9),
            ..ItemContainer::default()
        }],
        ..PlayerUpdateLoot::default()
    };
    let update = open.to_bytes().unwrap();
    s.apply(Some(&own()), 1, &rpc(6, state_ids::UPDATE_LOOT, update.clone()));
    assert!(!s.loot.is_open(), "another player's loot");
    s.apply(Some(&own()), 1, &rpc(5, state_ids::UPDATE_LOOT, update));
    let mut panel = 7u32.to_le_bytes().to_vec();
    panel.extend(b"generic");
    s.apply(Some(&own()), 1, &rpc(5, state_ids::RPC_OPEN_LOOT_PANEL, panel));
    assert_eq!(s.loot.entity, 42);
    assert_eq!(s.loot.panel, "generic");
    assert_eq!(s.loot.containers[0].uid, ItemContainerId(9));

    let closed = PlayerUpdateLoot::default().to_bytes().unwrap();
    s.apply(Some(&own()), 1, &rpc(5, state_ids::UPDATE_LOOT, closed));
    assert_eq!(s.loot, crate::state::Loot::default());
}

#[test]
fn player_state_applies_our_updated_item_container() {
    let belt = UpdateItemContainer {
        r#type: crate::inventory::BELT as i32,
        container: vec![ItemContainer {
            contents: vec![Item {
                uid: ItemId(77),
                held_entity: NetworkableId(88),
                ..Item::default()
            }],
            ..ItemContainer::default()
        }],
    };
    let args = belt.to_bytes().unwrap();
    let mut s = PlayerState::default();
    s.apply(None, 1, &rpc(5, inv_ids::UPDATED_ITEM_CONTAINER, args.clone()));
    assert_eq!(s.inventory.find(77), None, "own player not known yet");
    s.apply(Some(&own()), 1, &rpc(5, inv_ids::UPDATED_ITEM_CONTAINER, args));
    assert_eq!(s.inventory.find(77).map(|i| i.uid), Some(ItemId(77)));
    assert_eq!(s.inventory.held_entity(77), Some(88));
    assert_eq!(s.inventory.held_entity(78), None);
}
