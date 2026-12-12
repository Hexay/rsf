//! research/08 §3 steps 1–5 through the Inbound schedule.

use std::time::Duration;

use rsf_net::{GiveUserInformation, Packet, Payload, RequestUserInformation};

use super::harness::*;

#[test]
fn connect_asks_for_user_information() {
    let mut h = Harness::new();
    let out = h.connect(1);
    assert_eq!(
        packets(&out, 1),
        vec![Packet::RequestUserInformation(Box::new(
            RequestUserInformation
        ))]
    );
}

#[test]
fn approved_describes_the_loaded_map() {
    let mut h = Harness::new();
    h.connect(1);
    let out = h.give_user_info(1, user_info(76561198000000001));
    let ps = packets(&out, 1);
    let [Packet::Approved(a)] = ps.as_slice() else {
        panic!("expected only Approved, got {}", names(&ps).join(","));
    };
    let a = &a.0;
    assert_eq!(a.level.as_deref(), Some("Procedural Map"));
    assert_eq!((a.level_seed, a.level_size), (SEED, SIZE));
    assert_eq!(a.encryption, 0);
    assert!(a.level_transfer, "vanilla's server.leveltransfer default");
    // Present even when empty, as vanilla's pooled Approval (out/tap/25675327).
    assert_eq!(a.level_config.as_deref(), Some(""));
    assert_eq!(a.dns_endpoint.as_deref(), Some(""));
    assert_eq!(
        a.nexus_endpoint.as_deref(),
        Some("https://gw.facepunch.com/nexus/")
    );
    let w = h.sim.world().resource::<crate::world::WorldInfo>();
    assert_eq!(a.checksum.as_deref(), Some(w.checksum.as_str()));
}

fn kick_reason(info: GiveUserInformation) -> Option<String> {
    let mut h = Harness::new();
    h.connect(1);
    let out = h.send(1, info.encode().unwrap());
    assert!(
        kicked(&out, 1).is_none() || closed(&out, 1),
        "a kick closes the transport"
    );
    kicked(&out, 1)
}

#[test]
fn protocol_mismatch_kicks_like_vanilla() {
    let newer = GiveUserInformation {
        protocol: rsf_net::PROTOCOL + 1,
        ..user_info(5)
    };
    assert_eq!(
        kick_reason(newer).as_deref(),
        Some("Wrong Connection Protocol: Server update required!")
    );
    let older = GiveUserInformation {
        protocol: rsf_net::PROTOCOL - 1,
        ..user_info(5)
    };
    assert_eq!(
        kick_reason(older).as_deref(),
        Some("Wrong Connection Protocol: Client update required!")
    );
}

#[test]
fn bad_user_information_is_rejected() {
    assert_eq!(
        kick_reason(user_info(0)).as_deref(),
        Some("Invalid SteamID")
    );
    let blank = GiveUserInformation {
        username: " \t ".into(),
        ..user_info(5)
    };
    assert_eq!(kick_reason(blank).as_deref(), Some("Invalid Username"));
    let no_os = GiveUserInformation {
        os: String::new(),
        ..user_info(5)
    };
    assert_eq!(
        kick_reason(no_os).as_deref(),
        Some("Invalid Packet: User Information")
    );
}

#[test]
fn approved_goes_out_on_the_fifth_frame_after_user_information() {
    let mut h = Harness::new();
    h.connect(1);
    let mut out = h.send(1, user_info(76561198000000001).encode().unwrap());
    for _ in 0..4 {
        out.extend(h.advance(Duration::from_millis(1)));
    }
    assert!(packets(&out, 1).is_empty(), "{}", names(&packets(&out, 1)).join(","));
    let ps = packets(&h.advance(Duration::from_millis(1)), 1);
    assert!(matches!(ps.as_slice(), [Packet::Approved(_)]), "{}", names(&ps).join(","));
}

#[test]
fn second_user_information_is_a_state_error() {
    let mut h = Harness::new();
    h.connect(1);
    h.send(1, user_info(9).encode().unwrap());
    h.advance(Duration::from_secs(3));
    let out = h.send(1, user_info(9).encode().unwrap());
    assert_eq!(kicked(&out, 1).as_deref(), Some("Invalid connection state"));
}

#[test]
fn second_user_information_within_two_seconds_floods() {
    let mut h = Harness::new();
    h.connect(1);
    h.send(1, user_info(9).encode().unwrap());
    let out = h.send(1, user_info(9).encode().unwrap());
    assert_eq!(kicked(&out, 1).as_deref(), Some("Packet Flooding: User Information"));
}

#[test]
fn same_steamid_twice_is_rejected() {
    let mut h = Harness::new();
    h.join(1, 77);
    h.connect(2);
    let out = h.give_user_info(2, user_info(77));
    assert_eq!(
        kicked(&out, 2).as_deref(),
        Some("You are already connected as a player!")
    );
}

#[test]
fn ready_before_approved_is_ignored() {
    let mut h = Harness::new();
    h.connect(1);
    let out = h.send(1, ready());
    assert!(out.is_empty(), "vanilla drops Ready until connected");
}

#[test]
fn unhandled_message_kicks() {
    let mut h = Harness::new();
    h.connect(1);
    // QueueUpdate is server→client only.
    let out = h.send(1, rsf_net::QueueUpdate::default().encode().unwrap());
    assert_eq!(kicked(&out, 1).as_deref(), Some("Sent Unhandled Message"));
}

#[test]
fn connections_per_ip_are_limited() {
    let mut h = Harness::with(|c| c.max_connections_per_ip = 1);
    let addr = "127.0.0.9:1000".parse().unwrap();
    let addr2 = "127.0.0.9:1001".parse().unwrap();
    h.step(vec![crate::net::NetEvent::Connected {
        conn: crate::net::ConnId(1),
        addr,
    }]);
    let out = h.step(vec![crate::net::NetEvent::Connected {
        conn: crate::net::ConnId(2),
        addr: addr2,
    }]);
    assert_eq!(
        kicked(&out, 2).as_deref(),
        Some("Too many connections from this IP")
    );
}
