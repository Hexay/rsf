//! (a) Facepunch's native server against our client.

use std::time::Duration;

use rsf_raknet::{Config, DisconnectReason, Event, Priority, Profile, Reliability};

use crate::ffi::{self, Native, Packet};
use crate::sides::{OurClient, free_port, poll_until, wait};
use crate::traffic::{BIG_LEN, MODES, big, check, complete, schedule};

const GUID: u64 = 0x5253_465f_434c_4e54;

/// A native server and our client, connected; returns what the native side has received so far.
pub fn connected(
    cfg: Config,
    prepare: impl FnOnce(&mut OurClient),
) -> (Native, OurClient, Vec<Packet>) {
    let port = free_port();
    let guid = cfg.guid;
    let mut native = Native::server(port);
    let mut ours = OurClient::new(port, cfg);
    prepare(&mut ours);
    let mut got = Vec::new();
    let took = poll_until(15, || {
        ours.pump();
        got.extend(native.poll());
        ours.client.is_connected()
            && got
                .iter()
                .any(|p| p.id() == ffi::ID_NEW_INCOMING_CONNECTION)
    });
    let ids: Vec<u8> = got.iter().map(Packet::id).collect();
    let Some(took) = took else {
        panic!(
            "no handshake; native got {ids:?}, ours {:?}\n{}",
            ours.events,
            ours.link.trace()
        )
    };
    let nic = got
        .iter()
        .find(|p| p.id() == ffi::ID_NEW_INCOMING_CONNECTION)
        .map(|p| p.guid);
    assert_eq!(nic, Some(guid), "native names our GUID");
    assert_eq!(
        ours.client.server_guid(),
        Some(native.guid()),
        "reply 1 named the native GUID"
    );
    println!(
        "connected to native server in {took:?} at mtu {}",
        ours.client.mtu()
    );
    (native, ours, got)
}

pub fn rust_config() -> Config {
    Config::new(GUID, Profile::RUST)
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn native_server_and_our_client_exchange_every_mode() {
    let (mut native, mut ours, _) = connected(rust_config(), |_| {});
    assert_eq!(ours.client.mtu(), 1400);
    for (m, msg) in schedule() {
        let mode = &MODES[m];
        assert!(ours.client.send(
            msg.clone().into(),
            mode.ours,
            mode.channel,
            Priority::Normal
        ));
        native.send(GUID, &msg, mode.native, mode.channel.into());
    }
    assert!(ours.client.send(
        big().into(),
        Reliability::ReliableOrdered,
        0,
        Priority::Normal
    ));
    native.send(GUID, &big(), ffi::RELIABLE_ORDERED, 0);

    let mut at_native: Vec<Vec<u8>> = Vec::new();
    let took = wait("traffic both ways", 60, || {
        ours.pump();
        at_native.extend(native.poll().into_iter().map(|p| p.data));
        complete(&ours.messages()) && complete(&at_native)
    });
    println!(
        "native -> ours in {took:?}: {}",
        check(&ours.messages(), MODES.len())
    );
    println!("ours -> native: {}", check(&at_native, MODES.len()));

    native.close_connection(GUID);
    wait("our client to see the close", 5, || {
        ours.pump();
        ours.disconnected().is_some()
    });
    assert_eq!(ours.disconnected(), Some(&DisconnectReason::ServerClosed));
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn timeouts_are_detected_both_ways() {
    let cfg = Config {
        idle_timeout: Duration::from_secs(4),
        ..rust_config()
    };
    let (mut native, mut ours, _) = connected(cfg, |_| {});
    ours.link.inbound.blackhole = true;
    ours.link.outbound.blackhole = true;
    let mut lost = None;
    let took = wait("both sides to time out", 30, || {
        ours.pump();
        lost = lost.take().or_else(|| {
            native
                .poll()
                .into_iter()
                .find(|p| p.id() == ffi::ID_CONNECTION_LOST)
        });
        ours.disconnected().is_some() && lost.is_some()
    });
    assert_eq!(ours.disconnected(), Some(&DisconnectReason::Timeout));
    assert_eq!(lost.map(|p| p.guid), Some(GUID));
    println!("both timed out within {took:?} of the link going dark");
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn our_client_falls_back_to_1200_and_its_close_reaches_native() {
    let (mut native, mut ours, _) = connected(rust_config(), |c| {
        c.link.outbound.drop_if = Some(|d| d[0] == 0x05 && d.len() > 1200 - 28);
    });
    assert_eq!(ours.client.mtu(), 1200);
    assert!(ours.events.contains(&Event::Connected { mtu: 1200 }));
    assert!(ours.client.send(
        big().into(),
        Reliability::ReliableOrdered,
        0,
        Priority::Normal
    ));
    let mut at_native: Vec<Vec<u8>> = Vec::new();
    wait("the big message at mtu 1200", 30, || {
        ours.pump();
        at_native.extend(native.poll().into_iter().map(|p| p.data));
        at_native.iter().any(|m| m.len() == BIG_LEN)
    });

    ours.client.close(std::time::Instant::now());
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
