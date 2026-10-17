//! Byte-exact packets of the Rust profile. `NATIVE_*` are datagrams Facepunch's RakNet.dll sent
//! in `tests/interop` (transport headers only, no game payload).

use std::net::SocketAddr;

use bytes::{Bytes, BytesMut};

use super::datagram::{
    FLAG_ACK, FLAG_NACK, Frame, decode_acks, encode_acks, put_datagram_header, read_datagram_header,
};
use super::{ByteOrder, Reader, connected as c, offline as o};
use crate::Profile;

const P: Profile = Profile::RUST;
const LE: ByteOrder = ByteOrder::Little;
const MAGIC: &str = "00ffff00fefefefefdfdfdfd12345678";
const GUID_N: u64 = 0x0102_0304_0506_0708;
const GUID: &str = "0807060504030201";
/// 127.0.0.1:28015: IPv4 bytes inverted, port big endian even in a little-endian build.
const SERVER: &str = "04 80fffffe 6d6f";
/// 127.0.0.1:50000.
const CLIENT: &str = "04 80fffffe c350";
const UNASSIGNED: &str = "04ffffffff0000";

/// Native client's ConnectionRequest datagram (reliable frame, 18-byte body).
const NATIVE_REQUEST: &str =
    "84 ae5ca647 000000 40 9000 000000 09 8feba3470400a003 827c180100000000 00";
/// Native ACK of the datagram it read as 0x9000, echoing that datagram's "time".
const NATIVE_ACK: &str = "c0 00000040 0100 01 009000";
/// Native NACK of 0x8c18..=0x8fff: its 1000-datagram gap cap below 0x9000. No timestamp.
const NATIVE_NACK: &str = "a0 0100 00 188c00 ff8f00";

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn built(f: impl FnOnce(&mut BytesMut)) -> Vec<u8> {
    let mut out = BytesMut::new();
    f(&mut out);
    out.to_vec()
}

fn addr(s: &str) -> SocketAddr {
    s.parse().unwrap()
}

fn acks(d: &[u8]) -> Vec<(u32, u32)> {
    let mut got = vec![];
    decode_acks(d, P.format, |a, b| got.push((a, b))).unwrap();
    got
}

#[test]
fn open_connection_request_1_pads_to_1400_with_protocol_6() {
    let got = built(|b| o::open_connection_request_1(b, P.protocol_version, P.max_mtu()));
    let mut want = hex(&format!("05 {MAGIC} 06"));
    want.resize(1400 - 28, 0);
    assert_eq!(got, want);
    assert_eq!(o::parse_request_1(&got).unwrap(), (6, 1400));
    assert_eq!(P.mtu_sizes, [1400, 1200, 576]);
}

#[test]
fn replies_and_request_2_are_little_endian_without_security() {
    assert_eq!(
        built(|b| o::reply_1(b, LE, GUID_N, None, 1400)),
        hex(&format!("06 {MAGIC} {GUID} 00 7805"))
    );
    let got =
        built(|b| o::open_connection_request_2(b, LE, None, addr("127.0.0.1:28015"), 1400, GUID_N));
    assert_eq!(got, hex(&format!("07 {MAGIC} {SERVER} 7805 {GUID}")));
    let got = built(|b| o::reply_2(b, LE, GUID_N, addr("127.0.0.1:50000"), 1400));
    assert_eq!(got, hex(&format!("08 {MAGIC} {GUID} {CLIENT} 7805 00")));
    let got = built(|b| o::incompatible_protocol(b, LE, 6, GUID_N));
    assert_eq!(got, hex(&format!("19 06 {MAGIC} {GUID}")));
}

#[test]
fn unconnected_pong_appends_raw_bytes() {
    let got = built(|b| o::unconnected_pong(b, LE, 0x1122, GUID_N, b"", P.pong_length_prefix));
    assert_eq!(got, hex(&format!("1c 2211000000000000 {GUID} {MAGIC}")));
    let got = built(|b| o::unconnected_pong(b, LE, 0x1122, GUID_N, b"hi", P.pong_length_prefix));
    assert_eq!(got[33..], hex("6869"));
    let bedrock = built(|b| o::unconnected_pong(b, ByteOrder::Big, 0x1122, GUID_N, b"hi", true));
    assert_eq!(bedrock[33..], hex("0002 6869"));
}

#[test]
fn connection_request_and_accepted_carry_ten_addresses_and_64_bit_times() {
    let request = c::connection_request(LE, GUID_N, 0x33);
    assert_eq!(
        request.to_vec(),
        hex(&format!("09 {GUID} 3300000000000000 00"))
    );
    let list = UNASSIGNED.repeat(10);
    let got = c::connection_request_accepted(
        LE,
        addr("127.0.0.1:50000"),
        0x33,
        0x44,
        P.internal_addresses,
    );
    assert_eq!(
        got.to_vec(),
        hex(&format!(
            "10 {CLIENT} 0000 {list} 3300000000000000 4400000000000000"
        ))
    );
    assert_eq!(got.len(), 96);
    let got = c::new_incoming_connection(
        LE,
        addr("127.0.0.1:28015"),
        0x44,
        0x55,
        P.internal_addresses,
    );
    assert_eq!(
        got.to_vec(),
        hex(&format!(
            "13 {SERVER} {list} 4400000000000000 5500000000000000"
        ))
    );
    assert_eq!(got.len(), 94);
}

#[test]
fn connected_ping_pong_and_disconnect() {
    assert_eq!(
        c::connected_ping(LE, 0x66).to_vec(),
        hex("00 6600000000000000")
    );
    assert_eq!(
        c::connected_pong(LE, 0x66, 0x77).to_vec(),
        hex("03 6600000000000000 7700000000000000")
    );
    assert_eq!(c::disconnection_notification(), Bytes::from_static(&[0x15]));
}

#[test]
fn datagram_and_ack_headers_carry_a_timestamp_and_nacks_do_not() {
    let got = built(|b| put_datagram_header(b, P.format, 0x0a0b0c, 0x4433_2211));
    assert_eq!(
        got,
        hex("84 11223344 0c0b0a"),
        "flags, u32 LE time, u24 LE sequence"
    );
    let ack = built(|b| _ = encode_acks(b, P.format, FLAG_ACK, 0x4433_2211, &[1, 2, 3, 7], 1400));
    assert_eq!(ack, hex("c0 11223344 0200 00 010000 030000 01 070000"));
    let nack = built(|b| _ = encode_acks(b, P.format, FLAG_NACK, 0x4433_2211, &[9], 1400));
    assert_eq!(nack, hex("a0 0100 01 090000"));
}

#[test]
fn native_datagrams_decode() {
    let d = Bytes::from(hex(NATIVE_REQUEST));
    let mut r = Reader::new(&d, LE);
    assert_eq!(
        read_datagram_header(&mut r, P.format).unwrap(),
        (Some(0x47a6_5cae), 0)
    );
    let frame = Frame::decode(&mut r, &d).unwrap();
    assert_eq!((r.remaining(), frame.body.len()), (0, 18));
    assert_eq!(
        c::parse_connection_request(&frame.body, LE).unwrap(),
        0x0118_7c82,
        "a sane millisecond clock"
    );
    assert_eq!(acks(&hex(NATIVE_ACK)), [(0x9000, 0x9000)]);
    assert_eq!(acks(&hex(NATIVE_NACK)), [(0x8c18, 0x8fff)]);
}

#[test]
fn an_ack_with_b_and_as_skips_the_float() {
    let d = hex("e0 00000000 0000c03f 0100 01 050000");
    assert_eq!(acks(&d), [(5, 5)]);
}
