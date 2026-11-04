//! What outlives a death in PlayerState: the death marker (`Server_LogDeathMarker`, sent again in
//! `Client_ReceiveMarkers` until `Server_ClearMapMarkers`) and the hostility window
//! (`SetHostileLength` at the respawn's EnterGame).

use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Packet, Payload, RpcMessage};

use super::damage_fixture::*;
use super::harness::*;
use crate::entity::rpc::CLIENT_RECEIVE_MARKERS;
use crate::entity::rpc_server::ids;
use crate::net::NetCommand;

const CLIENT_ADD_NEW_DEATH_MARKER: u32 = 1_090_824_565;
const SET_HOSTILE_LENGTH: u32 = 2_932_979_989;

fn rpcs(out: &[NetCommand], conn: u64) -> Vec<(u32, Vec<u8>)> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => Some((r.name_id, r.args)),
            _ => None,
        })
        .collect()
}

/// Gotcha: `CallsPerSecond(1)` refuses a second call within ~2 s (TimeAverage blends the last second in).
fn rpc(h: &mut Harness, name_id: u32) -> Vec<NetCommand> {
    h.send(1, RpcMessage { entity: A_ID, name_id, args: Vec::new() }.encode().unwrap())
}

fn markers(h: &mut Harness) -> Option<Vec<u8>> {
    let out = rpc(h, ids::SERVER_REQUEST_MARKERS);
    rpcs(&out, 1).into_iter().find(|(n, _)| *n == CLIENT_RECEIVE_MARKERS).map(|r| r.1)
}

fn console(h: &mut Harness, conn: u64, cmd: &str) -> Vec<NetCommand> {
    h.send(conn, ConsoleCommandC2S(cmd.into()).encode().unwrap())
}

#[test]
fn a_death_logs_a_marker_until_the_player_clears_it() {
    let mut h = Harness::new();
    h.join(1, 7);
    assert_eq!(markers(&mut h), Some(Vec::new()));
    let out = console(&mut h, 1, "kill");
    assert!(rpcs(&out, 1).iter().any(|(n, a)| *n == CLIENT_ADD_NEW_DEATH_MARKER && !a.is_empty()));
    h.advance(Duration::from_millis(2100));
    let m = markers(&mut h);
    assert!(m.as_ref().is_some_and(|m| !m.is_empty()), "the death note is listed: {m:?}");
    rpc(&mut h, ids::SERVER_CLEAR_MAP_MARKERS);
    h.advance(Duration::from_millis(2100));
    assert_eq!(markers(&mut h), Some(Vec::new()));
}

#[test]
fn a_hostile_player_is_told_its_remaining_hostility_after_respawning() {
    let mut f = Fight::new();
    let out = f.swing(SPINE2, 1.2);
    assert!(rpcs(&out, 1).iter().any(|(n, _)| *n == SET_HOSTILE_LENGTH));
    console(&mut f.h, 1, "kill");
    f.wait(1.0);
    let mut out = console(&mut f.h, 1, "respawn");
    out.extend(f.wait(0.5));
    let left = rpcs(&out, 1)
        .into_iter()
        .find(|(n, _)| *n == SET_HOSTILE_LENGTH)
        .map(|(_, a)| f32::from_le_bytes(a[..4].try_into().unwrap()))
        .expect("SetHostileLength at EnterGame");
    assert!(left > 50.0 && left < 60.0, "{left}");
}
