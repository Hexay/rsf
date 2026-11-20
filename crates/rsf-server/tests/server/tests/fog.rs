//! `BasePlayer.hasSentFogOfWar`: the fog images go out at a connection's first EnterGame only —
//! not after a respawn — and again after a rejoin (`OnDisconnected` clears the flag).

use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Packet, Payload};

use super::harness::*;
use crate::entity::rpc::{FINISH_LOADING, RECEIVE_FOG_OF_WAR_IMAGES};
use crate::entity::{NetId, NetIndex};
use crate::net::NetCommand;

fn rpcs(out: &[NetCommand], conn: u64) -> Vec<u32> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => Some(r.name_id),
            _ => None,
        })
        .collect()
}

#[test]
fn fog_goes_out_once_per_connection() {
    let mut h = Harness::new();
    let mut out = h.join(1, 11);
    out.extend(h.advance(Duration::from_millis(200)));
    let first = rpcs(&out, 1);
    assert!(first.contains(&FINISH_LOADING) && first.contains(&RECEIVE_FOG_OF_WAR_IMAGES));

    let w = h.sim.world_mut();
    let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
    crate::combat::wounded::die(w, p, None);
    h.advance(Duration::from_millis(200));
    let mut out = h.send(1, ConsoleCommandC2S("respawn".into()).encode().unwrap());
    out.extend(h.advance(Duration::from_millis(500)));
    let again = rpcs(&out, 1);
    assert!(again.contains(&FINISH_LOADING), "the respawn's EnterGame ran");
    assert!(!again.contains(&RECEIVE_FOG_OF_WAR_IMAGES));

    h.disconnect(1);
    h.advance(Duration::from_millis(100));
    let mut out = h.join(2, 11);
    out.extend(h.advance(Duration::from_millis(200)));
    assert!(rpcs(&out, 2).contains(&RECEIVE_FOG_OF_WAR_IMAGES));
}
