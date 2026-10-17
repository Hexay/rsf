//! (b) Our server against Facepunch's native client.

use std::net::SocketAddr;
use std::time::Instant;

use rsf_raknet::{DisconnectReason, Priority, Profile, Reliability, ServerConfig};

use crate::ffi::{self, Native, Packet};
use crate::sides::{OurServer, poll_until, wait};
use crate::traffic::{MODES, big, check, complete, schedule};

const GUID: u64 = 0x5253_465f_5352_5652;

/// Our server and a native client, connected: `(native, ours, peer address, native's packets)`.
fn connected(prepare: impl FnOnce(&mut OurServer)) -> (Native, OurServer, SocketAddr, Vec<Packet>) {
    let mut ours = OurServer::new(ServerConfig::new(GUID, Profile::RUST));
    prepare(&mut ours);
    let mut native = Native::client(ours.port());
    let mut got = Vec::new();
    let took = poll_until(15, || {
        ours.pump();
        got.extend(native.poll());
        ours.connected().is_some()
            && got
                .iter()
                .any(|p| p.id() == ffi::ID_CONNECTION_REQUEST_ACCEPTED)
    });
    let ids: Vec<u8> = got.iter().map(Packet::id).collect();
    let Some(took) = took else {
        panic!(
            "no handshake; native got {ids:?}, ours {:?}\n{}",
            ours.events,
            ours.link.trace()
        )
    };
    let accepted = got
        .iter()
        .find(|p| p.id() == ffi::ID_CONNECTION_REQUEST_ACCEPTED)
        .map(|p| p.guid);
    assert_eq!(
        accepted,
        Some(GUID),
        "the native client pins our server GUID"
    );
    let Some((peer, guid, mtu)) = ours.connected() else {
        unreachable!("waited for it")
    };
    assert_eq!(guid, native.guid(), "request 2 carried the native GUID");
    println!("native client connected in {took:?} at mtu {mtu}");
    (native, ours, peer, got)
}

/// Sends every mode both ways and waits until both sides have everything.
fn exchange(native: &mut Native, ours: &mut OurServer, peer: SocketAddr, min_unreliable: usize) {
    for (m, msg) in schedule() {
        let mode = &MODES[m];
        assert!(ours.server.send(
            peer,
            msg.clone().into(),
            mode.ours,
            mode.channel,
            Priority::Normal
        ));
        native.send(GUID, &msg, mode.native, mode.channel.into());
    }
    assert!(ours.server.send(
        peer,
        big().into(),
        Reliability::ReliableOrdered,
        0,
        Priority::Normal
    ));
    native.send(GUID, &big(), ffi::RELIABLE_ORDERED, 0);
    let mut at_native: Vec<Vec<u8>> = Vec::new();
    let took = wait("traffic both ways", 90, || {
        ours.pump();
        at_native.extend(native.poll().into_iter().map(|p| p.data));
        complete(&ours.messages()) && complete(&at_native)
    });
    println!(
        "native -> ours in {took:?}: {}",
        check(&ours.messages(), min_unreliable)
    );
    println!("ours -> native: {}", check(&at_native, min_unreliable));
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn native_client_and_our_server_exchange_every_mode() {
    let (mut native, mut ours, peer, _) = connected(|_| {});
    let first = ours
        .link
        .tap_in
        .first()
        .map(|(_, d)| d.clone())
        .unwrap_or_default();
    assert_eq!(
        (first[0], first.len(), first[17]),
        (0x05, 1400 - 28, 6),
        "request 1: MTU 1400, protocol 6"
    );
    assert_eq!(ours.connected().map(|c| c.2), Some(1400));
    exchange(&mut native, &mut ours, peer, MODES.len());

    native.close_connection(GUID);
    wait("our server to see the close", 5, || {
        ours.pump();
        ours.disconnected().is_some()
    });
    assert_eq!(ours.disconnected(), Some(&DisconnectReason::ClientClosed));
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn loss_and_reordering_both_ways_keep_order() {
    let (mut native, mut ours, peer, _) = connected(|_| {});
    for faults in [&mut ours.link.inbound, &mut ours.link.outbound] {
        faults.drop_every = Some(10);
        faults.reverse_bursts = true;
    }
    exchange(&mut native, &mut ours, peer, 0);
    let stats = ours.server.stats(peer).expect("still connected");
    let our_nacks = ours
        .link
        .tap_out
        .iter()
        .filter(|d| d[0] & 0xe0 == 0xa0)
        .count();
    println!(
        "dropped {} in / {} out; we resent {} datagrams (native NACKs or timeouts) and sent {our_nacks} NACKs",
        ours.link.inbound.dropped, ours.link.outbound.dropped, stats.resent
    );
    assert!(stats.resent > 0 && our_nacks > 0);

    ours.link.inbound = Default::default();
    ours.link.outbound = Default::default();
    ours.server.close(peer, Instant::now());
    let mut bye = None;
    wait("native to see our close", 5, || {
        ours.pump();
        bye = bye.take().or_else(|| {
            native
                .poll()
                .into_iter()
                .find(|p| p.id() == ffi::ID_DISCONNECTION_NOTIFICATION)
        });
        bye.is_some()
    });
    assert_eq!(bye.map(|p| p.guid), Some(GUID));
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn native_client_tries_mtu_1400_then_1200_then_576() {
    let (_native, ours, _, _) = connected(|s| {
        s.link.inbound.drop_if = Some(|d| d[0] == 0x05 && d.len() > 576 - 28);
    });
    let mut sizes: Vec<usize> = ours
        .link
        .tap_in
        .iter()
        .filter(|(_, d)| d[0] == 0x05)
        .map(|(_, d)| d.len())
        .collect();
    println!("native request 1 sizes: {sizes:?}");
    sizes.dedup();
    assert_eq!(sizes, [1400 - 28, 1200 - 28, 576 - 28]);
    assert_eq!(ours.connected().map(|c| c.2), Some(576));
}
