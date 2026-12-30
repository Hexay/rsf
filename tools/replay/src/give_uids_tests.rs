use std::sync::Arc;

use capdiff::session::Pkt;
use rsf_net::{ConsoleCommandC2S, Direction, Packet, RpcMessage};
use rsf_proto::generated::global::ItemId;
use rsf_proto::generated::protobuf::{Item, ItemContainer, UpdateItemContainer};

const UPDATE: u32 = 7;
const MOVE: u32 = 8;
const APPLE: i32 = 1_548_091_822;

fn pkt(t: f64, dir: Direction, packet: Packet) -> Pkt {
    Pkt { t, dir, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 0 }
}

fn give(t: f64, command: &str) -> Pkt {
    pkt(t, Direction::ClientToServer, Packet::ConsoleCommandC2S(Box::new(ConsoleCommandC2S(command.to_owned()))))
}

fn rpc(t: f64, dir: Direction, name_id: u32, args: Vec<u8>) -> Pkt {
    pkt(t, dir, Packet::RpcMessage(Box::new(RpcMessage { entity: 1, name_id, args })))
}

fn moves(t: f64) -> Pkt {
    rpc(t, Direction::ClientToServer, MOVE, Vec::new())
}

/// An inventory update that shows `items` as (uid, amount).
fn update(t: f64, items: &[(u64, i32)]) -> Pkt {
    let contents = items.iter().map(|&(uid, amount)| Item { uid: ItemId(uid), itemid: APPLE, amount, ..Default::default() }).collect();
    let u = UpdateItemContainer { container: vec![ItemContainer { contents, ..Default::default() }], ..Default::default() };
    let Ok(raw) = rsf_net::NetWriter::new(rsf_net::MessageType::RPCMessage).finish_proto(&u) else { unreachable!() };
    rpc(t, Direction::ServerToClient, UPDATE, raw[1..].to_vec())
}

fn uids(packets: &[Pkt]) -> Vec<u64> {
    super::gives(packets, (0.0, 100.0), |id| id == UPDATE).iter().map(|g| g.1).collect()
}

fn apples(n: i32) -> String {
    format!("inventory.giveid {APPLE} {n}")
}

#[test]
fn a_give_is_the_one_new_uid_of_its_item_and_amount() {
    let p = [update(1.0, &[(5, 3)]), give(2.0, &apples(3)), update(2.1, &[(5, 3), (90, 3)]), give(3.0, "inventory.giveid \"1548091822\" \"2\""), update(3.1, &[(5, 3), (90, 3), (91, 2)])];
    assert_eq!(uids(&p), [90, 91]);
}

#[test]
fn a_give_without_an_item_of_its_own_keeps_its_place() {
    let merged = [update(1.0, &[(5, 3)]), give(2.0, &apples(3)), update(2.1, &[(5, 6)]), give(3.0, &apples(1)), update(3.1, &[(5, 6), (92, 1)])];
    assert_eq!(uids(&merged), [0, 92]);
    let two = [give(2.0, &apples(3)), update(2.1, &[(90, 3), (91, 3)])];
    assert_eq!(uids(&two), [0], "either could be it");
}

#[test]
fn an_item_shown_after_the_players_next_action_is_not_the_gives() {
    assert_eq!(uids(&[give(2.0, &apples(3)), moves(2.05), update(2.1, &[(90, 3)])]), [0]);
    assert_eq!(uids(&[give(2.0, &apples(3)), give(2.01, &apples(3)), update(2.1, &[(90, 3)])]), [0, 0], "either could be it");
}
