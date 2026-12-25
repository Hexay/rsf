//! Pings through `Server_AddPing` / `Server_RemovePing`: who may, the limits, who hears them, expiry.

use std::time::Duration;

use rsf_net::Packet;
use rsf_proto::generated::protobuf::{MapNote, MapNoteList, PlayerTeam};
use rsf_proto::{Limits, Message};

use super::damage_fixture::player;
use super::gun_mods::{GLASSES, GUN, harness};
use super::harness::*;
use super::metabolism_fixture::{give, rpc};
use crate::entity::Networkable;
use crate::entity::inventory::update_active_item;
use crate::net::NetCommand;

const ADD: u32 = 3_618_659_425;
const REMOVE: u32 = 1_032_755_717;
const PINGS: u32 = 7_100_101;
const TEAM: u32 = 7_100_102;

struct Pinger(Harness);

impl Pinger {
    /// Players 1 and 2 in one team; 1 looks through binoculars.
    fn new() -> Self {
        let mut h = harness();
        let mut pool = h.sim.world_mut().resource_mut::<crate::truth::StringPool>();
        pool.insert("Client_ReceivePings", PINGS);
        pool.insert("CLIENT_ReceiveTeamInfo", TEAM);
        let mut p = Self(h);
        p.hold(GLASSES);
        let (a, b) = (player(&p.0, 1), player(&p.0, 2));
        let w = p.0.sim.world_mut();
        let team = crate::teams::create_team(w);
        crate::teams::add_player(w, team, a);
        crate::teams::add_player(w, team, b);
        p
    }

    fn hold(&mut self, item: i32) {
        let (uid, _) = give(&mut self.0, 1, item, 1);
        let me = player(&self.0, 1);
        update_active_item(self.0.sim.world_mut(), me, uid);
    }

    fn call(&mut self, id: u32, args: Vec<u8>) -> Vec<NetCommand> {
        // CallsPerSecond(3) blends in the previous second's count
        self.0.advance(Duration::from_millis(700));
        let net = self.0.sim.world().get::<Networkable>(player(&self.0, 1)).unwrap().id.0;
        self.0.send(1, rpc(net, id, args))
    }

    fn add(&mut self, x: f32, kind: i32) -> Vec<NetCommand> {
        let mut args: Vec<u8> = [x, 1.0, 2.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        args.extend(kind.to_le_bytes());
        args.push(1);
        self.call(ADD, args)
    }
}

fn args(out: &[NetCommand], conn: u64, name: u32) -> Option<Vec<u8>> {
    let of = |p| if let Packet::RpcMessage(r) = p { (r.name_id == name).then_some(r.args) } else { None };
    packets(out, conn).into_iter().filter_map(of).next_back()
}

fn own(out: &[NetCommand]) -> Option<Vec<MapNote>> {
    args(out, 1, PINGS).map(|a| MapNoteList::decode(&a, Limits::NONE).unwrap().notes)
}

fn mates(out: &[NetCommand], conn: u64) -> Option<Vec<MapNote>> {
    args(out, conn, TEAM).map(|a| PlayerTeam::decode(&a, Limits::NONE).unwrap().team_pings)
}

#[test]
fn a_ping_reaches_its_owner_and_the_team() {
    let mut p = Pinger::new();
    let out = p.add(5.0, 3);
    let notes = own(&out).unwrap();
    assert_eq!((notes.len(), notes[0].icon, notes[0].colour_index, notes[0].is_ping, notes[0].total_duration), (1, 11, 0, true, 10.0));
    assert_eq!(mates(&out, 2).unwrap().len(), 1);
    assert!(mates(&out, 1).unwrap().is_empty(), "one's own pings aren't the team's");
    assert!(args(&out, 2, PINGS).is_none());
}

#[test]
fn a_second_one_close_by_is_refused_and_the_sixth_replaces_the_oldest() {
    let mut p = Pinger::new();
    p.add(5.0, 0);
    assert!(own(&p.add(5.5, 0)).is_none());
    assert_eq!(own(&p.add(5.5, 1)).unwrap().len(), 2, "another kind may");
    for x in [10.0, 20.0, 30.0] {
        p.add(x, 0);
    }
    let notes = own(&p.add(40.0, 0)).unwrap();
    assert_eq!(notes.iter().map(|n| n.world_position.x).collect::<Vec<_>>(), [5.5, 10.0, 20.0, 30.0, 40.0]);
}

#[test]
fn one_is_removed_by_its_index() {
    let mut p = Pinger::new();
    p.add(5.0, 0);
    p.add(10.0, 0);
    assert!(own(&p.call(REMOVE, 2i32.to_le_bytes().to_vec())).is_none());
    assert!(own(&p.call(REMOVE, (-1i32).to_le_bytes().to_vec())).is_none());
    let out = p.call(REMOVE, 0i32.to_le_bytes().to_vec());
    assert_eq!(own(&out).unwrap()[0].world_position.x, 10.0);
    assert_eq!(mates(&out, 2).unwrap().len(), 1);
}

#[test]
fn it_expires_after_ten_seconds() {
    let mut p = Pinger::new();
    p.add(5.0, 0);
    assert!(own(&p.0.advance(Duration::from_secs(9))).is_none());
    let out = p.0.advance(Duration::from_secs(2));
    assert!(own(&out).unwrap().is_empty());
    assert!(mates(&out, 2).unwrap().is_empty());
}

#[test]
fn a_plain_gun_cannot_ping() {
    let mut p = Pinger::new();
    p.hold(GUN);
    assert!(own(&p.add(5.0, 0)).is_none());
}
