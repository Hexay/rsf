//! Disconnect, kicks and shutdown.

use std::time::Duration;

use rsf_net::{DestroyMode, EntityDestroy, Packet, Payload, TickStream};

use super::harness::*;
use crate::conn::Connections;
use crate::entity::groups::{Groups, SubscriberIndex};
use crate::entity::{NetId, NetIndex};
use crate::math::Vec3;
use crate::net::ConnId;

/// A's player and its three containers come first.
const B_ID: u64 = A_ID + 4;

#[test]
fn disconnect_despawns_and_tells_the_viewers() {
    let mut h = Harness::new();
    h.join(1, 11);
    h.join(2, 22);
    let out = h.disconnect(2);
    assert!(
        packets(&out, 1).contains(&Packet::EntityDestroy(Box::new(EntityDestroy {
            id: B_ID,
            mode: DestroyMode::NONE,
        })))
    );
    assert!(packets(&out, 2).is_empty(), "nothing to a gone connection");
    let w = h.sim.world();
    assert!(!w.resource::<NetIndex>().0.contains_key(&NetId(B_ID)));
    assert!(!w.resource::<SubscriberIndex>().0.contains_key(&ConnId(2)));
    assert!(!w.resource::<Connections>().0.contains_key(&ConnId(2)));
    assert!(w.resource::<Groups>().groups_of(ConnId(2)).is_empty());
    assert!(!w.resource::<Groups>().groups_of(ConnId(1)).is_empty());
}

#[test]
fn client_disconnect_reason_closes() {
    let mut h = Harness::new();
    h.join(1, 11);
    let out = h.send(1, rsf_net::DisconnectReason("bye".into()).encode().unwrap());
    assert!(closed(&out, 1));
    assert!(h.sim.world().resource::<Connections>().0.is_empty());
}

#[test]
fn shutdown_kicks_everyone() {
    let mut h = Harness::new();
    h.join(1, 11);
    h.join(2, 22);
    let now = h.now;
    let out = h.sim.shutdown(now, Vec::new());
    for c in [1, 2] {
        assert_eq!(kicked(&out, c).as_deref(), Some("Server Shutting Down"));
        assert!(closed(&out, c));
    }
}

#[test]
fn silent_player_is_kicked_after_playertimeout() {
    let mut h = Harness::with(|c| c.player_timeout = Duration::from_secs(3));
    h.join(1, 11);
    let mut a = TickStream::default();
    h.send(1, tick(&mut a, Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO));
    let mut out = Vec::new();
    for _ in 0..25 {
        out.extend(h.advance(Duration::from_millis(100)));
    }
    assert!(kicked(&out, 1).is_none(), "2.5 s is within the timeout");
    for _ in 0..20 {
        out.extend(h.advance(Duration::from_millis(100)));
    }
    assert_eq!(kicked(&out, 1).as_deref(), Some("Unresponsive"));
}
