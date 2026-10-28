//! Crafted RakNet datagrams in Facepunch's layout (all little-endian, u32 datagram timestamps):
//! ACK/NACK storms, frames with edge split/order/reliable fields, split floods, odd offline
//! handshakes, and plain garbage.

use bytes::{Bytes, BytesMut};
use rsf_raknet::wire::Format;
use rsf_raknet::wire::datagram::{FLAG_ACK, FLAG_NACK, FLAG_VALID, Frame, Reliability, Split, put_datagram_header};
use rsf_raknet::wire::offline;

use super::rig::addr;
use crate::rng::Rng;

const F: Format = Format::RUST;
const RELIABILITIES: [Reliability; 8] = [
    Reliability::Unreliable,
    Reliability::UnreliableSequenced,
    Reliability::Reliable,
    Reliability::ReliableOrdered,
    Reliability::ReliableSequenced,
    Reliability::UnreliableWithAck,
    Reliability::ReliableWithAck,
    Reliability::ReliableOrderedWithAck,
];
const SERVER_PORT: u16 = 28015;

fn u24(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes()[..3]);
}

/// An ACK or NACK with `records` ranges, some spanning the whole 24-bit space.
pub fn acks(rng: &mut Rng, nack: bool) -> Vec<u8> {
    let mut d = vec![FLAG_VALID | if nack { FLAG_NACK } else { FLAG_ACK }];
    if !nack {
        d.extend_from_slice(&(rng.u64() as u32).to_le_bytes());
    }
    let records = *rng.pick(&[1u16, 16, 500, u16::MAX]).unwrap_or(&1);
    d.extend_from_slice(&records.to_le_bytes());
    let real = usize::from(records).min(rng.range(1, 400));
    for _ in 0..real {
        let single = rng.chance(0.3);
        d.push(u8::from(single));
        let start = if rng.chance(0.5) { 0 } else { rng.u64() as u32 & 0xFF_FFFF };
        u24(&mut d, start);
        if !single {
            u24(&mut d, if rng.chance(0.5) { 0xFF_FFFF } else { start.wrapping_sub(1) & 0xFF_FFFF });
        }
    }
    d
}

fn edge_u32(rng: &mut Rng) -> u32 {
    *rng.pick(&[0, 1, 2, 8191, 8192, 8193, 65_535, 0x7FFF_FFFF, u32::MAX]).unwrap_or(&0)
}

/// One data datagram of 1-4 frames with random reliability, indices and split headers.
pub fn frames(rng: &mut Rng, seq: u32) -> Vec<u8> {
    let mut out = BytesMut::new();
    put_datagram_header(&mut out, F, seq & 0xFF_FFFF, rng.u64() as u32);
    for _ in 0..rng.range(1, 4) {
        let split = rng.chance(0.5).then(|| Split {
            count: if rng.chance(0.5) { edge_u32(rng) } else { rng.range(1, 64) as u32 },
            id: if rng.chance(0.5) { rng.below(4) as u16 } else { rng.u64() as u16 },
            index: if rng.chance(0.5) { edge_u32(rng) } else { rng.below(64) as u32 },
        });
        let body_len = if rng.chance(0.05) { 0 } else { rng.range(1, 300) };
        let mut body = rng.bytes(body_len);
        if let Some(b) = body.first_mut() {
            *b = *rng.pick(&[0x00, 0x03, 0x09, 0x10, 0x13, 0x15, 0x86, 0x8c, *b]).unwrap_or(b);
        }
        let f = Frame {
            reliability: RELIABILITIES[rng.below(8)],
            reliable_index: if rng.chance(0.5) { edge_u32(rng) & 0xFF_FFFF } else { rng.below(64) as u32 },
            sequence_index: rng.u64() as u32 & 0xFF_FFFF,
            order_index: if rng.chance(0.5) { edge_u32(rng) & 0xFF_FFFF } else { rng.below(64) as u32 },
            order_channel: if rng.chance(0.7) { rng.below(32) as u8 } else { rng.byte() },
            split,
            body: Bytes::from(body),
        };
        f.encode(&mut out, F);
    }
    out.to_vec()
}

/// Many distinct split ids, each one part of a large count: what a reassembly buffer must bound.
pub fn split_flood(rng: &mut Rng, seq: u32, id0: u16) -> Vec<Vec<u8>> {
    (0..rng.range(8, 64))
        .map(|i| {
            let mut out = BytesMut::new();
            put_datagram_header(&mut out, F, (seq + i as u32) & 0xFF_FFFF, 0);
            Frame {
                reliability: Reliability::ReliableOrdered,
                reliable_index: (seq + i as u32) & 0xFF_FFFF,
                sequence_index: 0,
                order_index: 0,
                order_channel: 0,
                split: Some(Split { count: 8192, id: id0.wrapping_add(i as u16), index: rng.below(8192) as u32 }),
                body: Bytes::from(rng.bytes(1000)),
            }
            .encode(&mut out, F);
            out.to_vec()
        })
        .collect()
}

/// Offline handshake packets with odd MTUs and GUIDs.
pub fn offline(rng: &mut Rng) -> Vec<u8> {
    let mut out = BytesMut::new();
    let mtu = *rng.pick(&[0u16, 1, 46, 400, 576, 1400, 1500, u16::MAX]).unwrap_or(&576);
    if rng.chance(0.5) {
        offline::open_connection_request_1(&mut out, if rng.chance(0.8) { 6 } else { rng.byte() }, mtu.max(30));
        if rng.chance(0.3) {
            out.truncate(rng.below(out.len() + 1));
        }
    } else {
        let cookie = rng.chance(0.2).then(|| rng.u64() as u32);
        offline::open_connection_request_2(&mut out, F.byte_order, cookie, addr(SERVER_PORT), mtu, rng.u64());
    }
    out.to_vec()
}

pub fn garbage(rng: &mut Rng) -> Vec<u8> {
    let n = rng.range(0, 1600);
    let mut d = rng.bytes(n);
    if let Some(b) = d.first_mut() {
        *b = *rng.pick(&[0x84, 0x8c, 0xc0, 0xa0, 0x05, 0x07, 0x01, 0xff, *b]).unwrap_or(b);
    }
    d
}

/// A datagram with a few bytes flipped, cut or appended.
pub fn corrupt(rng: &mut Rng, d: &mut Vec<u8>) {
    match rng.below(3) {
        0 => {
            for _ in 0..rng.range(1, 4) {
                if !d.is_empty() {
                    let i = rng.below(d.len());
                    d[i] ^= 1 << rng.below(8);
                }
            }
        }
        1 => d.truncate(rng.below(d.len() + 1)),
        _ => {
            let n = rng.range(1, 32);
            d.extend(rng.bytes(n));
        }
    }
}
