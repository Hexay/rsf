//! Every encoder against its parser, in both byte orders.

use std::net::SocketAddr;

use bytes::{BufMut, Bytes, BytesMut};

use super::datagram::{FLAG_ACK, FLAG_NACK, Frame, Reliability, Split, decode_acks, encode_acks};
use super::offline::*;
use super::{ByteOrder, Format, Reader, WriteExt};

const ORDERS: [ByteOrder; 2] = [ByteOrder::Big, ByteOrder::Little];

#[test]
fn server_replies_parse_as_the_client_reads_them() {
    for o in ORDERS {
        let mut buf = BytesMut::new();
        open_connection_request_1(&mut buf, 11, 1400);
        assert_eq!(parse_request_1(&buf).unwrap(), (11, 1400));
        for cookie in [None, Some(0xdead_beef)] {
            let mut buf = BytesMut::new();
            reply_1(&mut buf, o, 9, cookie, 1400);
            let want = Reply1 {
                server_guid: 9,
                cookie,
                mtu: 1400,
            };
            assert_eq!(parse_reply_1(&buf, o).unwrap(), want);
            let mut buf = BytesMut::new();
            let server = "10.0.0.1:19132".parse().unwrap();
            open_connection_request_2(&mut buf, o, cookie, server, 1400, 77);
            let want = Request2 {
                cookie,
                mtu: 1400,
                client_guid: 77,
            };
            assert_eq!(parse_request_2(&buf, o, cookie.is_some()).unwrap(), want);
        }
        let client: SocketAddr = "10.0.0.2:5000".parse().unwrap();
        let mut buf = BytesMut::new();
        reply_2(&mut buf, o, 9, client, 1400);
        let want = Reply2 {
            server_guid: 9,
            client_addr: client,
            mtu: 1400,
        };
        assert_eq!(parse_reply_2(&buf, o).unwrap(), want);

        let mut buf = BytesMut::new();
        unconnected_ping(&mut buf, o, 123, 5);
        assert_eq!(parse_unconnected_ping(&buf, o).unwrap(), 123);
        for prefix in [false, true] {
            let mut buf = BytesMut::new();
            unconnected_pong(&mut buf, o, 123, 9, b"MCPE;x", prefix);
            let want = Pong {
                time: 123,
                server_guid: 9,
                data: Bytes::from_static(b"MCPE;x"),
            };
            assert_eq!(parse_pong(&buf, o, prefix).unwrap(), want);
        }
    }
}

#[test]
fn reply_1_with_and_without_cookie() {
    let mut buf = BytesMut::new();
    buf.put_u8(ID_OPEN_CONNECTION_REPLY_1);
    buf.put_magic();
    buf.put_u64(42);
    buf.put_u8(1);
    buf.put_u32(0xdead_beef);
    buf.put_u16(1400);
    let want = Reply1 {
        server_guid: 42,
        cookie: Some(0xdead_beef),
        mtu: 1400,
    };
    assert_eq!(parse_reply_1(&buf, ByteOrder::Big).unwrap(), want);

    let mut buf = BytesMut::new();
    buf.put_u8(ID_OPEN_CONNECTION_REPLY_1);
    buf.put_magic();
    buf.put_u64(42);
    buf.put_u8(0);
    buf.put_u16(1200);
    assert_eq!(parse_reply_1(&buf, ByteOrder::Big).unwrap().cookie, None);
}

#[test]
fn frame_roundtrip_all_reliabilities() {
    for format in [Format::BEDROCK, Format::RUST] {
        for bits in 0..8 {
            for split in [
                None,
                Some(Split {
                    count: 3,
                    id: 5,
                    index: 1,
                }),
            ] {
                let reliability = Reliability::from_bits(bits);
                let ordered = reliability.is_ordered() || reliability.is_sequenced();
                let f = Frame {
                    reliability,
                    reliable_index: if reliability.is_reliable() { 7 } else { 0 },
                    sequence_index: if reliability.is_sequenced() { 3 } else { 0 },
                    order_index: if ordered { 9 } else { 0 },
                    order_channel: if ordered { 2 } else { 0 },
                    split,
                    body: Bytes::from_static(b"hello"),
                };
                let mut buf = BytesMut::new();
                f.encode(&mut buf, format);
                assert_eq!(buf.len(), f.encoded_len());
                let buf = buf.freeze();
                let mut r = Reader::new(&buf, format.byte_order);
                assert_eq!(Frame::decode(&mut r, &buf).unwrap(), f);
            }
        }
    }
}

#[test]
fn acks_merge_ranges_and_respect_limit() {
    for format in [Format::BEDROCK, Format::RUST] {
        let mut buf = BytesMut::new();
        let used = encode_acks(
            &mut buf,
            format,
            FLAG_ACK,
            0,
            &[1, 2, 3, 5, 0xff_ffff, 0],
            1400,
        );
        assert_eq!(used, 6);
        let mut got = vec![];
        decode_acks(&buf, format, |a, b| got.push((a, b))).unwrap();
        assert_eq!(got, vec![(1, 3), (5, 5), (0xff_ffff, 0)]);

        let mut buf = BytesMut::new();
        assert_eq!(
            encode_acks(&mut buf, format, FLAG_NACK, 0, &[1, 3, 5], 3 + 8),
            2
        );
    }
}
