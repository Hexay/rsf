use bytes::BytesMut;

use super::*;
use crate::wire::datagram::{Split, put_datagram_header};

const FORMAT: Format = Format::RUST;

fn conn_with_mtu(now: Instant, mtu: u16) -> Conn {
    let (idle_timeout, ping_interval) = (Duration::from_secs(10), Duration::from_secs(5));
    let recv_limits = crate::Profile::BEDROCK.server_recv_limits;
    let cfg = ConnConfig {
        format: FORMAT,
        mtu,
        idle_timeout,
        ping_interval,
        recv_limits,
        congestion_window: true,
    };
    Conn::new(now, cfg, now)
}

fn conn(now: Instant) -> Conn {
    conn_with_mtu(now, 1400)
}

/// `n` reliable datagrams from a peer, one message each.
fn datagrams(now: Instant, n: u8) -> Vec<Bytes> {
    let mut peer = conn(now);
    (0..n)
        .map(|i| {
            peer.queue(
                Bytes::from(vec![0x8c, i]),
                Reliability::ReliableOrdered,
                0,
                Priority::Normal,
            );
            peer.send.pack(now, 1000).expect("one datagram per message")
        })
        .collect()
}

/// One datagram holding one frame.
fn datagram(seq: u32, time: u32, reliability: Reliability, split: Option<Split>) -> Bytes {
    let body = Bytes::from_static(b"\x8c");
    let frame = Frame {
        reliability,
        reliable_index: 0,
        sequence_index: 0,
        order_index: 0,
        order_channel: 0,
        split,
        body,
    };
    let mut d = BytesMut::new();
    put_datagram_header(&mut d, FORMAT, seq, time);
    frame.encode(&mut d, FORMAT);
    d.freeze()
}

fn ack_ranges(datagram: &Bytes) -> Vec<(u32, u32)> {
    let mut ranges = Vec::new();
    decode_acks(datagram, FORMAT, |a, b| ranges.push((a, b))).unwrap();
    ranges
}

#[test]
fn mtu_below_the_floor_is_raised() {
    let now = Instant::now();
    let mut c = conn_with_mtu(now, 20);
    c.queue(
        Bytes::from(vec![1u8; 5000]),
        Reliability::ReliableOrdered,
        0,
        Priority::Normal,
    );
    let sent: Vec<Bytes> = std::iter::from_fn(|| c.poll_transmit(now)).collect();
    let max = usize::from(o::MIN_MTU - o::UDP_OVERHEAD);
    assert!(
        sent.len() > 5000 / max && sent.iter().all(|d| d.len() <= max),
        "{} datagrams",
        sent.len()
    );
}

#[test]
fn split_abuse_ends_the_connection() {
    let t0 = Instant::now();
    let mut c = conn(t0);
    let d = datagram(
        0,
        0,
        Reliability::Reliable,
        Some(Split {
            count: 100_000,
            id: 0,
            index: 0,
        }),
    );
    assert_eq!(
        c.handle_datagram(t0, &d),
        Err(DisconnectReason::Protocol("BadSplit".into()))
    );
}

#[test]
fn acks_echo_the_newest_datagram_time() {
    let t0 = Instant::now();
    let mut c = conn(t0);
    for (seq, time) in [(0, 0x1111_1111), (2, 0xabcd_ef01), (1, 0x2222_2222)] {
        c.handle_datagram(t0, &datagram(seq, time, Reliability::Unreliable, None))
            .unwrap();
    }
    let ack = c.poll_transmit(c.poll_timeout()).unwrap();
    assert_eq!(
        ack[..5],
        [0xc0, 0x01, 0xef, 0xcd, 0xab],
        "flags, then datagram 2's time (LE)"
    );
    assert_eq!(ack_ranges(&ack), [(0, 2)]);
}

#[test]
fn acks_wait_for_the_tick_and_cover_everything_since() {
    let t0 = Instant::now();
    let mut c = conn(t0);
    for d in datagrams(t0, 5) {
        c.handle_datagram(t0, &d).unwrap();
    }
    let early = c.poll_transmit(t0);
    assert_eq!(
        early,
        None,
        "no ACK before the tick; got {:02x?}",
        early.as_deref().map(|d| &d[..d.len().min(12)])
    );
    let tick = c.poll_timeout();
    assert!(tick > t0 && tick <= t0 + ACK_TICK, "{:?}", tick - t0);
    let ack = c.poll_transmit(tick).expect("one ACK at the tick");
    assert_eq!(ack[0] & FLAG_ACK, FLAG_ACK);
    assert_eq!(ack_ranges(&ack), [(0, 4)]);
    assert_eq!(c.poll_transmit(tick), None);
}

#[test]
fn reordered_datagrams_are_not_nacked() {
    let t0 = Instant::now();
    let mut c = conn(t0);
    let d = datagrams(t0, 3);
    for i in [0, 2, 1] {
        c.handle_datagram(t0, &d[i]).unwrap();
    }
    let tick = c.poll_timeout();
    let sent: Vec<Bytes> = std::iter::from_fn(|| c.poll_transmit(tick)).collect();
    assert!(
        sent.iter().all(|d| d[0] & FLAG_NACK == 0),
        "datagram 1 arrived before the tick"
    );
    assert_eq!(
        sent.iter().flat_map(ack_ranges).collect::<Vec<_>>(),
        [(0, 2)]
    );
}
