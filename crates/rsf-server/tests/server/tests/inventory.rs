//! The default loadout, its held entities, MoveItem/ItemCmd with their checks, the active item.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::generated::global::ItemId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, UpdateItemContainer};

use super::harness::*;
use crate::entity::held::{Held, entity_flags};
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::rpc_inventory::{ITEM_CMD, MOVE_ITEM};
use crate::entity::saved::LimitNetworking;
use crate::entity::{NetId, NetIndex};
use crate::item::moves::{BELT, MAIN};
use crate::math::Vec3;

const MAIN_UID: u64 = A_ID + 1;
const ROCK: u64 = A_ID + 4;
const ROCK_HELD: u64 = A_ID + 5;
const TORCH: u64 = A_ID + 6;
const TORCH_HELD: u64 = A_ID + 7;

pub(super) fn rpc(name_id: u32, args: Vec<u8>) -> Vec<u8> {
    RpcMessage {
        entity: A_ID,
        name_id,
        args,
    }
    .encode()
    .unwrap()
}

fn move_args(item: u64, container: u64, slot: i8, amount: u32) -> Vec<u8> {
    let mut a = item.to_le_bytes().to_vec();
    a.extend(container.to_le_bytes());
    a.push(slot as u8);
    a.extend(amount.to_le_bytes());
    a.extend(0i32.to_le_bytes());
    a
}

fn inv(h: &Harness) -> PlayerInventory {
    let w = h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
    w.get::<PlayerInventory>(e).unwrap().clone()
}

fn held(h: &Harness, id: u64) -> (Held, bool) {
    let w = h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(id)];
    (
        w.get::<Held>(e).unwrap().clone(),
        w.get::<LimitNetworking>(e).is_some(),
    )
}

fn snapshots(out: &[crate::net::NetCommand], conn: u64) -> Vec<ProtoEntity> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::Entities(e) => Some(e.entity),
            _ => None,
        })
        .collect()
}

pub fn updates(out: &[crate::net::NetCommand], conn: u64) -> Vec<UpdateItemContainer> {
    use rsf_proto::Message;
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER => {
                UpdateItemContainer::decode(&r.args, rsf_proto::Limits::NONE).ok()
            }
            _ => None,
        })
        .collect()
}

#[test]
fn respawn_gives_rock_and_torch_with_held_entities_like_vanilla() {
    let mut h = Harness::new();
    let out = h.join(1, 7);
    let snaps = snapshots(&out, 1);
    let own = snaps
        .iter()
        .rev()
        .find(|e| e.base_player.is_some())
        .unwrap();
    let belt = own
        .base_player
        .as_ref()
        .unwrap()
        .inventory
        .as_ref()
        .unwrap()
        .inv_belt
        .as_ref()
        .unwrap();
    let got: Vec<_> = belt
        .contents
        .iter()
        .map(|i| {
            (
                i.uid.0,
                i.itemid,
                i.slot,
                i.held_entity.0,
                i.condition_data.as_ref().map(|c| c.condition),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (ROCK, 963_906_841, 0, ROCK_HELD, Some(100.0)),
            (TORCH, 795_236_088, 1, TORCH_HELD, Some(50.0))
        ]
    );
    let o = &belt.contents[0].ownership[0];
    assert_eq!(
        (o.reason.as_deref(), o.username.as_deref(), o.amount),
        (Some("ownership.born"), Some("player7"), 1)
    );
    // The owner gets the held entities: parented to its hand, Disabled, heldEntity.itemUID.
    let rock = snaps
        .iter()
        .find(|e| e.base_networkable.as_ref().unwrap().uid.0 == ROCK_HELD)
        .unwrap();
    assert_eq!(
        rock.parent.as_ref().map(|p| (p.uid.0, p.bone)),
        Some((A_ID, 3_079_023_150))
    );
    assert_eq!(
        rock.base_entity.as_ref().unwrap().flags,
        entity_flags::DISABLED
    );
    assert_eq!(rock.held_entity.as_ref().unwrap().item_uid, ItemId(ROCK));
    assert!(rock.base_melee.as_ref().unwrap().can_throw_as_projectile);
    assert_eq!(
        rock.base_networkable.as_ref().unwrap().group,
        own.base_networkable.as_ref().unwrap().group
    );
}

#[test]
fn held_entities_are_hidden_from_other_players_until_held() {
    let mut h = Harness::new();
    h.join(1, 7);
    let out = h.join(2, 8);
    let others: Vec<u64> = snapshots(&out, 2)
        .iter()
        .map(|e| e.base_networkable.as_ref().unwrap().uid.0)
        .collect();
    assert!(
        others.contains(&A_ID) && !others.contains(&ROCK_HELD),
        "limitNetworking"
    );
}

#[test]
fn tick_active_item_holds_and_holsters() {
    let mut h = Harness::new();
    h.join(1, 7);
    let (mut s, _) = h.wake(1, Vec3::ZERO);
    h.send(1, tick_holding(&mut s, Vec3::ZERO, Vec3::ZERO, 0, ROCK));
    assert_eq!(inv(&h).active_item, ROCK);
    let (rock, limited) = held(&h, ROCK_HELD);
    assert_eq!((rock.flags, limited), (entity_flags::HELD, false));
    let out = h.advance_updates();
    let own = snapshots(&out, 1)
        .into_iter()
        .find(|e| e.base_player.is_some())
        .unwrap();
    assert_eq!(
        own.base_player.unwrap().held_entity,
        ItemId(ROCK),
        "svActiveItemID"
    );
    h.send(1, tick_holding(&mut s, Vec3::ZERO, Vec3::ZERO, 0, TORCH));
    assert_eq!(
        (held(&h, ROCK_HELD).0.flags, held(&h, ROCK_HELD).1),
        (entity_flags::DISABLED, true)
    );
    assert_eq!(held(&h, TORCH_HELD).0.flags, entity_flags::HELD);
}

#[test]
fn move_item_moves_and_sends_the_dirty_containers() {
    let mut h = Harness::new();
    h.join(1, 7);
    let out = h.send(1, rpc(MOVE_ITEM, move_args(ROCK, MAIN_UID, 5, 0)));
    let i = inv(&h);
    assert_eq!(i.containers.find(ROCK).map(|(c, _)| c), Some(MAIN));
    assert_eq!(i.containers.item(ROCK).unwrap().position, 5);
    let ups = updates(&out, 1);
    // Wear too: still dirty from ServerInitialize, as in vanilla until the first update.
    assert_eq!(ups.iter().map(|u| u.r#type).collect::<Vec<_>>(), [0, 1, 2]);
    let main = &ups[0].container[0];
    assert_eq!((main.uid.0, main.contents.len()), (MAIN_UID, 1));
}

#[test]
fn move_item_refuses_bad_slots_foreign_items_and_locked_containers() {
    let mut h = Harness::new();
    h.join(1, 7);
    h.join(2, 8);
    let before = inv(&h);
    h.send(1, rpc(MOVE_ITEM, move_args(ROCK, MAIN_UID, -2, 0)));
    h.send(1, rpc(MOVE_ITEM, move_args(ROCK, 999_999, 0, 0)));
    // B's rock, through B's own player entity is FromOwner-rejected; through A it is unknown.
    let b_rock = B_ID + 4;
    h.send(1, rpc(MOVE_ITEM, move_args(b_rock, MAIN_UID, 0, 0)));
    assert_eq!(inv(&h).containers, before.containers);
    {
        let w = h.sim.world_mut();
        let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
        w.get_mut::<PlayerInventory>(e).unwrap().containers.0[MAIN].flags |=
            crate::item::container_flags::IS_LOCKED;
    }
    h.send(1, rpc(MOVE_ITEM, move_args(ROCK, MAIN_UID, 0, 0)));
    assert_eq!(
        inv(&h).containers.find(ROCK).map(|(c, _)| c),
        Some(BELT),
        "locked target"
    );
}

#[test]
fn malformed_move_item_kicks_with_vanilla_reason() {
    let mut h = Harness::new();
    h.join(1, 7);
    let out = h.send(1, rpc(MOVE_ITEM, vec![1, 2, 3]));
    assert_eq!(kicked(&out, 1).as_deref(), Some("RPC Error in MoveItem"));
}

#[test]
fn moving_while_holding_another_item_sends_main() {
    let mut h = Harness::new();
    h.join(1, 7);
    let (mut s, _) = h.wake(1, Vec3::ZERO);
    h.send(1, tick_holding(&mut s, Vec3::ZERO, Vec3::ZERO, 0, ROCK));
    let out = h.send(1, rpc(MOVE_ITEM, move_args(TORCH, MAIN_UID, 0, 0)));
    let ups = updates(&out, 1);
    let main = ups.iter().find(|u| u.r#type == 0).expect("main update");
    assert_eq!(main.container[0].contents.len(), 1);
}

#[test]
fn moving_the_active_item_holsters_it_first() {
    let mut h = Harness::new();
    h.join(1, 7);
    let (mut s, _) = h.wake(1, Vec3::ZERO);
    h.send(1, tick_holding(&mut s, Vec3::ZERO, Vec3::ZERO, 0, ROCK));
    h.send(1, rpc(MOVE_ITEM, move_args(ROCK, MAIN_UID, 0, 0)));
    assert_eq!(inv(&h).active_item, 0);
    assert!(held(&h, ROCK_HELD).1);
}

#[test]
fn item_cmd_drop_spawns_a_world_item() {
    let mut h = Harness::new();
    h.join(1, 7);
    let mut args = TORCH.to_le_bytes().to_vec();
    args.extend(4u32.to_le_bytes());
    args.extend(b"drop");
    let slot = inv(&h).containers.item(TORCH).unwrap().position;
    let out = h.send(1, rpc(ITEM_CMD, args));
    assert!(inv(&h).containers.find(TORCH).is_none());
    let sent = snapshots(&out, 1).into_iter().find_map(|s| s.world_item?.item).unwrap();
    assert_eq!((sent.uid, sent.slot), (ItemId(TORCH), slot), "Spawn's snapshot goes before RemoveFromContainer");
    let w = h.sim.world();
    let mut q = w
        .try_query::<&crate::entity::world_item::WorldItem>()
        .unwrap();
    assert_eq!(q.iter(w).map(|wi| (wi.0.uid, wi.0.position)).collect::<Vec<_>>(), [(TORCH, 0)]);
    assert_eq!(held(&h, TORCH_HELD).0.owner, None, "ClearOwnerPlayer");
}

#[test]
fn inventory_update_flushes_dirty_containers_a_second_after_waking() {
    let mut h = Harness::new();
    h.join(1, 7);
    h.wake(1, Vec3::ZERO);
    let mut run = |n| -> Vec<i32> {
        let out: Vec<_> = (0..n)
            .flat_map(|_| h.advance(Duration::from_millis(100)))
            .collect();
        updates(&out, 1).iter().map(|u| u.r#type).collect()
    };
    assert!(run(8).is_empty(), "the invoke starts 1 s after EndSleeping");
    assert_eq!(run(4), [0, 1, 2]);
}
