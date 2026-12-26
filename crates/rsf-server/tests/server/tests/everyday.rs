//! Small player actions through their RPC or command: a wounded player's door, the text on a note, promoting the
//! team mate looked at, a favourite sleeping bag.

use rsf_net::{ConsoleCommandC2S, Packet, Payload};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::RespawnInformation;

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::Builder;
use super::harness::packets;
use crate::base::door::{RPC_CLOSE_DOOR, RPC_OPEN_DOOR};
use crate::base::door_wounded::{RPC_NOTIFY_CLOSE, RPC_NOTIFY_OPEN};
use crate::base::flags::OPEN;
use crate::combat::wounded::WOUNDED;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, life};
use crate::math::Vec3;
use rsf_physics::Quat;

fn console(b: &mut Builder, conn: u64, line: &str) -> Vec<Packet> {
    let out = b.h.send(conn, ConsoleCommandC2S(line.into()).encode().unwrap());
    packets(&out, conn)
}

fn replies(ps: &[Packet]) -> Vec<&str> {
    ps.iter().filter_map(|p| if let Packet::ConsoleMessage(m) = p { Some(m.0.as_str()) } else { None }).collect()
}

fn is_open(b: &Builder, id: u64) -> bool {
    world_flags(b, id) & OPEN != 0
}

fn call(b: &mut Builder, id: u64, name: u32) {
    rpc(b, id, name, Vec::new());
}

/// Player 1 crawls beside a closed wooden door: its id.
fn crawling() -> (Builder, u64) {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    stand(&mut b, 1, out);
    let p = b.player();
    b.h.sim.world_mut().get_mut::<Player>(p).unwrap().set(WOUNDED, true);
    (b, id_of(&d))
}

#[test]
fn a_crawler_opens_and_closes_a_door_it_announced() {
    let (mut b, id) = crawling();
    call(&mut b, id, RPC_OPEN_DOOR);
    assert!(!is_open(&b, id), "not announced");
    call(&mut b, id, RPC_NOTIFY_OPEN);
    advance(&mut b, 1000);
    call(&mut b, id, RPC_OPEN_DOOR);
    assert!(!is_open(&b, id), "too early");
    advance(&mut b, 1700);
    call(&mut b, id, RPC_OPEN_DOOR);
    assert!(is_open(&b, id));
    advance(&mut b, 1500);
    call(&mut b, id, RPC_NOTIFY_CLOSE);
    advance(&mut b, 2700);
    call(&mut b, id, RPC_CLOSE_DOOR);
    assert!(!is_open(&b, id));
}

#[test]
fn a_crawlers_announcement_lapses_after_five_seconds() {
    let (mut b, id) = crawling();
    call(&mut b, id, RPC_NOTIFY_OPEN);
    advance(&mut b, 5300);
    call(&mut b, id, RPC_OPEN_DOOR);
    assert!(!is_open(&b, id));
    call(&mut b, id, RPC_NOTIFY_OPEN);
    advance(&mut b, 2700);
    call(&mut b, id, RPC_OPEN_DOOR);
    assert!(is_open(&b, id), "a new one works");
}

#[test]
fn a_note_takes_its_owners_text() {
    let (mut b, _) = base(0.0, 0.0, 85);
    second_player(&mut b, Vec3::new(3.0, 0.0, 3.0));
    let uid = b.give_main("sleepingbag", 1);
    let text = |b: &Builder| {
        let inv = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap();
        crate::item::save::save_item(inv.containers.item(uid).unwrap()).text
    };
    console(&mut b, 1, &format!("note.update {uid} \"door code 1234\""));
    assert_eq!(text(&b).as_deref(), Some("door code 1234"));
    console(&mut b, 2, &format!("note.update {uid} \"mine\""));
    assert_eq!(text(&b).as_deref(), Some("door code 1234"), "another's item");
    console(&mut b, 1, &format!("note.update {uid} \"{}\"", "x".repeat(2000)));
    assert_eq!(text(&b).map(|t| t.len()), Some(1024));
}

#[test]
fn the_leader_promotes_the_mate_it_looks_at() {
    let (mut b, _) = base(0.0, 0.0, 85);
    let ground = |x: f32, z: f32| Vec3::new(x, super::building::h(x), z);
    let mate = second_player(&mut b, ground(10.0, 12.0));
    stand(&mut b, 1, ground(10.0, 10.0));
    let me = b.player();
    let w = b.h.sim.world_mut();
    let team = crate::teams::create_team(w);
    crate::teams::add_player(w, team, me);
    crate::teams::add_player(w, team, mate);
    crate::teams::set_leader(w, team, 7);
    let leader = |b: &Builder| crate::teams::find(b.h.sim.world(), team).unwrap().leader;
    let look = |b: &mut Builder, q: Quat| b.h.sim.world_mut().get_mut::<Player>(me).unwrap().body_rotation = q;
    look(&mut b, Quat { x: 0.0, y: 1.0, z: 0.0, w: 0.0 });
    console(&mut b, 1, "relationshipmanager.promote");
    assert_eq!(leader(&b), 7, "looks away");
    look(&mut b, Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 });
    console(&mut b, 1, "relationshipmanager.promote");
    assert_eq!(leader(&b), 8);
}

#[test]
fn the_dead_mark_a_bag_as_favourite() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let (bag, _) = deploy(&mut b, &f, "sleepingbag", BAG, origin_offset());
    let line = format!("respawn_sleepingbag_favourite {} 1", id_of(&bag));
    assert_eq!(replies(&console(&mut b, 1, &line)), ["Can only modify while dead"]);
    let p = b.player();
    b.h.sim.world_mut().get_mut::<Player>(p).unwrap().lifestate = life::DEAD;
    let ps = console(&mut b, 1, &line);
    let mut sent = ps.iter().filter_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == crate::entity::rpc::ON_RESPAWN_INFORMATION => Some(&r.args),
        _ => None,
    });
    let info = RespawnInformation::decode(sent.next_back().unwrap(),rsf_proto::Limits::NONE).unwrap();
    assert!(info.spawn_options[0].favourite);
    assert_eq!(replies(&console(&mut b, 1, "respawn_sleepingbag_favourite 0 1")), ["Missing sleeping bag ID"]);
}
