//! Vanilla's recorded `realtimeSinceStartup` reads (`clocks::reads`), fed call by call.

use rsf_net::{ConsoleCommandC2S, NetReader, Packet, Payload};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{PlayerTeam, RespawnInformation};
use serde_json::{Value, json};

use super::base_fixture::*;
use super::base_harness::*;
use super::harness::{Harness, packets};
use crate::clocks::reads::{BAG_TIMER, BAG_UNLOCK, TEAM_CREATE, TEAM_SEND, TEAM_START};
use crate::gather::pins::SpawnPins;
use crate::truth::StringPool;

const A: u64 = 76561198000000011;
const B: u64 = 76561198000000012;
const INFO: u32 = 1;

fn pin(h: &mut Harness, reads: Value) {
    let w = h.sim.world_mut();
    let mut pins = SpawnPins::default();
    pins.clocks.real_read = serde_json::from_value(reads).unwrap();
    w.insert_resource(pins);
}

/// A recorded call of `site` at ours' present `Time.time`.
fn call(h: &Harness, site: &str, rts: &[f32]) -> Value {
    let tt = crate::determinism::start::time(h.sim.world()).to_bits();
    json!({ "t": 0.0, "tt": tt, "state": site, "rts": rts.iter().map(|r| r.to_bits()).collect::<Vec<_>>() })
}

fn team_harness() -> Harness {
    let mut h = Harness::with(|c| c.startup = vec![format!("moderatorid {A}")]);
    h.sim.world_mut().resource_mut::<StringPool>().insert("CLIENT_ReceiveTeamInfo", INFO);
    h.join(1, A);
    h.join(2, B);
    h
}

fn lifetimes(h: &mut Harness, conn: u64, line: &str) -> Vec<f32> {
    let out = h.send(conn, ConsoleCommandC2S(line.into()).encode().unwrap());
    packets(&out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == INFO => Some(NetReader::new(&r.args).proto::<PlayerTeam>(Limits::rpc()).unwrap().team_lifetime),
            _ => None,
        })
        .collect()
}

#[test]
fn a_created_teams_lifetime_is_the_sends_read_less_the_creations() {
    let mut h = team_harness();
    let (create, send) = (call(&h, TEAM_CREATE, &[1000.25]), call(&h, TEAM_SEND, &[1000.375]));
    pin(&mut h, json!({ "0": [create], A.to_string(): [send] }));
    assert_eq!(lifetimes(&mut h, 1, "relationshipmanager.trycreateteam"), [0.125]);
}

#[test]
fn a_loaded_team_counts_from_the_start_the_mark_found() {
    let mut h = team_harness();
    // `Load` leaves teamStartTime at 0
    let create = call(&h, TEAM_CREATE, &[0.0]);
    pin(&mut h, json!({ "0": [create] }));
    lifetimes(&mut h, 1, "relationshipmanager.trycreateteam");
    let mark = json!({ "t": -5.0, "tt": 0, "state": TEAM_START, "rt": 200.0f32.to_bits() });
    let (first, second) = (call(&h, TEAM_SEND, &[1000.5]), call(&h, TEAM_SEND, &[1000.75]));
    pin(&mut h, json!({ "1": [mark], A.to_string(): [first, second] }));
    let p = super::damage_fixture::player(&h, 1);
    for want in [800.5, 800.75] {
        crate::teams::update::team_update(h.sim.world_mut(), p, false);
        let out = h.advance(std::time::Duration::from_millis(1));
        let sent = packets(&out, 1).into_iter().find_map(|m| match m {
            Packet::RpcMessage(r) if r.name_id == INFO => Some(NetReader::new(&r.args).proto::<PlayerTeam>(Limits::rpc()).unwrap().team_lifetime),
            _ => None,
        });
        assert_eq!(sent, Some(want));
    }
}

#[test]
fn a_placed_bags_unlock_reads_the_clock_as_often_as_vanilla() {
    let (mut b, f) = base(1.5, 0.0, 50);
    let timer = call(&b.h, BAG_TIMER, &[1000.0, 1000.125, 1000.25]);
    let unlock = call(&b.h, BAG_UNLOCK, &[1000.5, 1000.75]);
    pin(&mut b.h, json!({ "7": [timer, unlock] }));
    let (_, ps) = deploy(&mut b, &f, "sleepingbag", BAG, origin_offset());
    let info = ps
        .iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == crate::entity::rpc::ON_RESPAWN_INFORMATION => {
                Some(NetReader::new(&r.args).proto::<RespawnInformation>(Limits::NONE).unwrap())
            }
            _ => None,
        })
        .next_back()
        .expect("NotifyPlayer");
    assert_eq!(info.spawn_options[0].unlock_seconds, 1000.25 + 300.0 - 1000.75);
}
