mod limits;

use std::time::{Duration, Instant};

use bytes::Bytes;

use super::*;
use crate::Profile;
use crate::types::Priority;
use crate::wire::datagram::{Frame, Reliability, Split, decode_acks, read_datagram_header};
use crate::wire::{Format, Reader};

const MTU_PAYLOAD: usize = 1400 - 28;
const SERVER: RecvLimits = Profile::BEDROCK.server_recv_limits;
/// The format with every optional field, so lengths below include the timestamp.
const F: Format = Format::RUST;
const HEADER: usize = F.data_header_len();

/// Queues one normal-priority message on `channel`.
fn push(send: &mut SendQueue, body: Bytes, reliability: Reliability, channel: u8) {
    send.push(body, reliability, channel, Priority::Normal, MTU_PAYLOAD);
}

fn deliver(recv: &mut RecvState, datagram: &Bytes) {
    let mut r = Reader::new(datagram, F.byte_order);
    let (time, seq) = read_datagram_header(&mut r, F).unwrap();
    recv.on_datagram(seq, time);
    while r.remaining() > 0 {
        recv.on_frame(Frame::decode(&mut r, datagram).unwrap(), datagram.len())
            .unwrap();
    }
}

fn drain(send: &mut SendQueue, now: Instant) -> Vec<Bytes> {
    std::iter::from_fn(|| send.pack(now, MTU_PAYLOAD)).collect()
}

fn body(i: usize, len: usize) -> Bytes {
    (0..len)
        .map(|j| (i * 31 + j) as u8)
        .collect::<Vec<_>>()
        .into()
}

#[test]
fn ordered_split_messages_survive_reordering_and_duplicates() {
    let now = Instant::now();
    let mut send = SendQueue::new(false, F, now);
    let msgs: Vec<Bytes> = (0..20)
        .map(|i| body(i, if i % 3 == 0 { 5000 } else { 40 }))
        .collect();
    for m in &msgs {
        push(&mut send, m.clone(), Reliability::ReliableOrdered, 0);
    }
    let mut datagrams = drain(&mut send, now);
    assert!(datagrams.iter().all(|d| d.len() <= MTU_PAYLOAD));
    datagrams.reverse();
    let dup = datagrams[2].clone();
    datagrams.push(dup);

    let mut recv = RecvState::new(SERVER, F);
    for d in &datagrams {
        deliver(&mut recv, d);
    }
    assert_eq!(recv.ready.drain(..).collect::<Vec<_>>(), msgs);
    assert_eq!(recv.buffered(), 0, "everything buffered was handed over");
}

#[test]
fn nacked_datagrams_are_resent_and_acks_clear_in_flight() {
    let now = Instant::now();
    let mut send = SendQueue::new(false, F, now);
    for i in 0..5 {
        push(&mut send, body(i, 1000), Reliability::ReliableOrdered, 0);
    }
    let first = drain(&mut send, now);
    assert_eq!(first.len(), 5);

    let mut recv = RecvState::new(SERVER, F);
    for (i, d) in first.iter().enumerate() {
        if i != 1 {
            deliver(&mut recv, d);
        }
    }
    assert_eq!(recv.ready.len(), 1, "messages after the gap wait for it");

    let mut ranges = vec![];
    while let Some(ack) = recv.poll_ack(MTU_PAYLOAD) {
        let nack = ack[0] & crate::wire::datagram::FLAG_NACK != 0;
        decode_acks(&ack, F, |a, b| ranges.push((nack, a, b))).unwrap();
    }
    for &(nack, a, b) in &ranges {
        if nack {
            send.on_nack(a, b)
        } else {
            send.on_ack(now, a, b)
        }
    }
    assert_eq!(ranges.iter().filter(|r| r.0).count(), 1);

    for d in drain(&mut send, now) {
        deliver(&mut recv, &d);
    }
    assert_eq!(recv.ready.len(), 5);
}

#[test]
fn unacked_datagrams_resend_after_rto() {
    let now = Instant::now();
    let mut send = SendQueue::new(false, F, now);
    push(&mut send, body(0, 10), Reliability::Reliable, 0);
    push(&mut send, body(1, 10), Reliability::Unreliable, 0);
    assert_eq!(drain(&mut send, now).len(), 1);
    let deadline = send.next_resend().unwrap();
    send.on_timeout(deadline - Duration::from_millis(1));
    assert!(send.pack(now, MTU_PAYLOAD).is_none());
    send.on_timeout(deadline);
    let resent = drain(&mut send, deadline);
    assert_eq!(resent.len(), 1);
    assert_eq!(
        resent[0].len(),
        HEADER + 3 + 3 + 10,
        "only the reliable frame is resent"
    );
}

/// A windowed queue holding `n` messages of one datagram each.
fn windowed(n: usize) -> SendQueue {
    let mut send = SendQueue::new(true, F, Instant::now());
    for i in 0..n {
        push(&mut send, body(i, 1000), Reliability::ReliableOrdered, 0);
    }
    send
}

#[test]
fn a_burst_leaves_one_window_at_a_time() {
    let now = Instant::now();
    let mut send = windowed(100);
    assert_eq!(send.queued_bytes(), 100_000);
    let (mut flights, mut next) = (vec![], 0);
    while send.queued_bytes() > 0 {
        let flight = drain(&mut send, now).len() as u32;
        assert_eq!(send.in_flight(), flight as usize);
        send.on_ack(now, next, next + flight - 1);
        next += flight;
        flights.push(flight);
    }
    assert_eq!(
        flights,
        [10, 20, 40, 30],
        "slow start doubles the window per round trip"
    );
    assert_eq!((send.in_flight(), send.resent()), (0, 0));
}

#[test]
fn pings_pass_a_closed_window_and_a_flush_ignores_it() {
    let now = Instant::now();
    let mut send = windowed(20);
    assert_eq!(drain(&mut send, now).len(), 10);
    send.push_control(body(0, 9));
    let ping = drain(&mut send, now);
    assert_eq!(
        ping.iter().map(Bytes::len).collect::<Vec<_>>(),
        [HEADER + 3 + 9]
    );
    assert_eq!(send.flush(now, MTU_PAYLOAD).len(), 10);
}

#[test]
fn a_resend_timeout_shrinks_the_window_and_backs_off() {
    let t0 = Instant::now();
    let mut send = windowed(20);
    assert_eq!(drain(&mut send, t0).len(), 10);
    let first = send.next_resend().unwrap();
    send.on_timeout(first);
    assert_eq!((send.in_flight(), send.resent(), send.window()), (0, 10, 2));

    let resent = drain(&mut send, first);
    assert_eq!(resent.len(), 2);
    let mut r = Reader::new(&resent[0], F.byte_order);
    r.take(HEADER).unwrap();
    assert_eq!(
        Frame::decode(&mut r, &resent[0]).unwrap().reliable_index,
        0,
        "the oldest datagram goes first"
    );
    assert_eq!(send.next_resend().unwrap() - first, (first - t0) * 2);
}

#[test]
fn a_gap_on_one_channel_does_not_hold_back_another() {
    let now = Instant::now();
    let mut send = SendQueue::new(false, F, now);
    for i in 0..4 {
        push(
            &mut send,
            body(i, 1000),
            Reliability::ReliableOrdered,
            (i % 2 * 3) as u8,
        );
    }
    let datagrams = drain(&mut send, now);
    let mut recv = RecvState::new(SERVER, F);
    for d in &datagrams[1..] {
        deliver(&mut recv, d);
    }
    let got: Vec<Bytes> = recv.ready.drain(..).collect();
    assert_eq!(
        got,
        [body(1, 1000), body(3, 1000)],
        "channel 3 flows; channel 0 waits for 0"
    );
    deliver(&mut recv, &datagrams[0]);
    assert_eq!(
        recv.ready.drain(..).collect::<Vec<_>>(),
        [body(0, 1000), body(2, 1000)]
    );
}

#[test]
fn immediate_messages_jump_the_queue_but_keep_their_order_index() {
    let now = Instant::now();
    let mut send = SendQueue::new(false, F, now);
    push(&mut send, body(0, 1000), Reliability::ReliableOrdered, 0);
    send.push(
        body(1, 1000),
        Reliability::ReliableOrdered,
        0,
        Priority::Immediate,
        MTU_PAYLOAD,
    );
    let datagrams = drain(&mut send, now);
    let first = |d: &Bytes| {
        let mut r = Reader::new(d, F.byte_order);
        r.take(HEADER).unwrap();
        Frame::decode(&mut r, d).unwrap()
    };
    assert_eq!(
        (first(&datagrams[0]).body, first(&datagrams[0]).order_index),
        (body(1, 1000), 1)
    );
    let mut recv = RecvState::new(SERVER, F);
    for d in &datagrams {
        deliver(&mut recv, d);
    }
    assert_eq!(
        recv.ready.drain(..).collect::<Vec<_>>(),
        [body(0, 1000), body(1, 1000)]
    );
}
