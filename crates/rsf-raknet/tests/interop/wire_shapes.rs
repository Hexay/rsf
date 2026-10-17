//! Byte layouts report 10 could only infer, read off what the native server actually sends.

use std::collections::BTreeSet;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use rsf_raknet::Profile;
use rsf_raknet::wire::datagram::{FLAG_ACK, FLAG_NACK, FLAG_VALID, Frame, read_datagram_header};
use rsf_raknet::wire::{ByteOrder, Format, Reader, connected as c, offline as o};

use crate::ffi::Native;
use crate::sides::{OurClient, free_port, wait};
use crate::vs_native_server::{connected, rust_config};

const FORMAT: Format = Profile::RUST.format;
const LE: ByteOrder = FORMAT.byte_order;

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Unsplit frame bodies of every data datagram in `tap`.
fn bodies(tap: &[Bytes]) -> Vec<Bytes> {
    let mut out = Vec::new();
    for d in tap
        .iter()
        .filter(|d| d[0] & (FLAG_VALID | FLAG_ACK | FLAG_NACK) == FLAG_VALID)
    {
        let mut r = Reader::new(d, LE);
        read_datagram_header(&mut r, FORMAT).expect("datagram header");
        while r.remaining() > 0 {
            let f = Frame::decode(&mut r, d).expect("frame");
            if f.split.is_none() {
                out.push(f.body);
            }
        }
    }
    out
}

/// Parses an ACK/NACK strictly: a timestamp on ACKs only, no float, nothing after the last record.
fn strict_ack_records(d: &[u8]) -> usize {
    let mut r = Reader::new(d, LE);
    let flags = r.u8().expect("flags");
    assert_eq!(flags & 0x1f, 0, "no B/AS or other flag bits in {}", hex(d));
    if flags & FLAG_ACK != 0 {
        r.u32().expect("echoed time");
    }
    let count = r.u16().expect("record count");
    for _ in 0..count {
        let single = r.bool().expect("single flag");
        r.u24_le().expect("min");
        if !single {
            r.u24_le().expect("max");
        }
    }
    assert_eq!(r.remaining(), 0, "trailing bytes in ACK {}", hex(d));
    usize::from(count)
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn unconnected_pong_is_raw_and_empty() {
    let port = free_port();
    let _native = Native::server(port);
    // Never pumped: only its link is used, so it sends no handshake.
    let mut ours = OurClient::new(port, rust_config());
    let mut ping = BytesMut::new();
    o::unconnected_ping(&mut ping, LE, 0x1234, 77);
    let server = ours.client.server();
    ours.link.send(server, ping.freeze());
    ours.link.flush();
    let mut pong = None;
    wait("an unconnected pong", 5, || {
        pong = pong.take().or_else(|| {
            ours.link
                .recv()
                .into_iter()
                .map(|(_, d)| d)
                .find(|d| d[0] == o::ID_UNCONNECTED_PONG)
        });
        pong.is_some()
    });
    let pong = pong.unwrap_or_default();
    println!("pong: {}", hex(&pong));
    assert_eq!(pong.len(), 33, "id, time, guid, magic and no payload");
    assert_eq!(
        o::parse_pong(&pong, LE, false).map(|p| (p.time, p.data.len())),
        Ok((0x1234, 0))
    );
}

#[test]
#[ignore = "needs RSF_RAKNET_DLL"]
fn native_server_handshake_and_connected_shapes() {
    let (native, mut ours, _) = connected(rust_config(), |_| {});
    let guid = rust_config().guid;
    wait("pings and pongs", 10, || {
        ours.pump();
        let b = bodies(
            &ours
                .link
                .tap_in
                .iter()
                .map(|(_, d)| d.clone())
                .collect::<Vec<_>>(),
        );
        b.iter().any(|m| m[0] == c::ID_CONNECTED_PING)
            && b.iter().any(|m| m[0] == c::ID_CONNECTED_PONG)
    });
    std::thread::sleep(Duration::from_millis(50));
    ours.pump();
    let tap: Vec<Bytes> = ours.link.tap_in.iter().map(|(_, d)| d.clone()).collect();

    let reply_1 = tap
        .iter()
        .find(|d| d[0] == o::ID_OPEN_CONNECTION_REPLY_1)
        .expect("reply 1");
    println!("reply 1: {}", hex(reply_1));
    assert_eq!(reply_1.len(), 28);
    let parsed = o::parse_reply_1(reply_1, LE).expect("reply 1 parses");
    assert_eq!(
        (parsed.server_guid, parsed.cookie, parsed.mtu),
        (native.guid(), None, 1400)
    );
    let reply_2 = tap
        .iter()
        .find(|d| d[0] == o::ID_OPEN_CONNECTION_REPLY_2)
        .expect("reply 2");
    println!("reply 2: {}", hex(reply_2));
    assert_eq!(reply_2.len(), 35);
    let parsed = o::parse_reply_2(reply_2, LE).expect("reply 2 parses");
    assert_eq!(
        (parsed.client_addr, parsed.mtu),
        (ours.link.local_addr(), 1400)
    );

    let messages = bodies(&tap);
    let accepted = messages
        .iter()
        .find(|m| m[0] == c::ID_CONNECTION_REQUEST_ACCEPTED)
        .expect("accepted");
    println!("accepted ({} B): {}", accepted.len(), hex(accepted));
    assert_eq!(
        accepted.len(),
        1 + 7 + 2 + 10 * 7 + 16,
        "10 internal addresses, two 64-bit times"
    );
    let ping = messages
        .iter()
        .find(|m| m[0] == c::ID_CONNECTED_PING)
        .expect("ping");
    let pong = messages
        .iter()
        .find(|m| m[0] == c::ID_CONNECTED_PONG)
        .expect("pong");
    println!("native ping: {}  pong: {}", hex(ping), hex(pong));
    assert_eq!((ping.len(), pong.len()), (9, 17), "64-bit timestamps");
    let rtt = native.last_ping(guid);
    println!("native's last ping to us: {rtt} ms");
    assert!((0..100).contains(&rtt), "native read our pongs");

    let flags: BTreeSet<u8> = tap
        .iter()
        .filter(|d| d[0] & FLAG_VALID != 0)
        .map(|d| d[0])
        .collect();
    println!("native datagram flag bytes: {:02x?}", flags);
    let acks: Vec<&Bytes> = tap
        .iter()
        .filter(|d| d[0] & FLAG_VALID != 0 && d[0] & (FLAG_ACK | FLAG_NACK) != 0)
        .collect();
    let records: usize = acks.iter().map(|d| strict_ack_records(d)).sum();
    println!(
        "{} ACK/NACK datagrams, {records} records, e.g. {}",
        acks.len(),
        acks.first().map(|d| hex(d)).unwrap_or_default()
    );
    assert!(!acks.is_empty());
}
