//! What a peer can make the receiver buffer, and what happens past [`RecvLimits`].

use super::*;

/// A reliable ordered frame; `order_index` doubles as its reliable index.
fn ordered(order_index: u32, split: Option<Split>, len: usize) -> Frame {
    let reliability = Reliability::ReliableOrdered;
    Frame {
        reliability,
        reliable_index: order_index,
        sequence_index: 0,
        order_index,
        order_channel: 0,
        split,
        body: body(0, len),
    }
}

/// The first error from feeding `frames` to a fresh receiver with `limits`.
fn first_error(limits: RecvLimits, frames: &[Frame]) -> Option<RecvError> {
    let mut recv = RecvState::new(limits, F);
    frames
        .iter()
        .find_map(|f| recv.on_frame(f.clone(), f.body.len()).err())
}

#[test]
fn a_split_costs_what_arrived_not_what_it_claims() {
    let mut recv = RecvState::new(SERVER, F);
    for id in 0..SERVER.max_splits as u16 {
        let last = Split {
            count: SERVER.max_split_parts,
            id,
            index: SERVER.max_split_parts - 1,
        };
        recv.on_frame(ordered(u32::from(id), Some(last), 1), 1)
            .unwrap();
    }
    assert!(
        recv.buffered() < 2048,
        "{} bytes charged for 16 one-byte fragments",
        recv.buffered()
    );
}

#[test]
fn split_abuse_is_refused() {
    let limits = RecvLimits {
        max_split_parts: 8,
        max_splits: 2,
        max_buffered_bytes: 1000,
    };
    let part = |id, count, index, order| ordered(order, Some(Split { count, id, index }), 10);
    assert_eq!(
        first_error(limits, &[part(0, 8, 0, 0), part(1, 8, 0, 1)]),
        None
    );
    assert_eq!(
        first_error(limits, &[part(0, 0, 0, 0)]),
        Some(RecvError::BadSplit)
    );
    assert_eq!(
        first_error(limits, &[part(0, 9, 0, 0)]),
        Some(RecvError::BadSplit)
    );
    assert_eq!(
        first_error(limits, &[part(0, 8, 8, 0)]),
        Some(RecvError::BadSplit)
    );
    let changed = [part(0, 8, 0, 0), part(0, 7, 1, 1)];
    assert_eq!(
        first_error(limits, &changed),
        Some(RecvError::BadSplit),
        "the count changed"
    );
    let three = [part(0, 8, 0, 0), part(1, 8, 0, 1), part(2, 8, 0, 2)];
    assert_eq!(first_error(limits, &three), Some(RecvError::TooManySplits));
    let big = |index| {
        ordered(
            index,
            Some(Split {
                count: 8,
                id: 0,
                index,
            }),
            600,
        )
    };
    assert_eq!(
        first_error(limits, &[big(0), big(1)]),
        Some(RecvError::BufferFull)
    );
}

#[test]
fn the_buffer_budget_covers_the_order_backlog_and_is_returned() {
    let limits = RecvLimits {
        max_buffered_bytes: 1000,
        ..SERVER
    };
    let early = [ordered(1, None, 300), ordered(2, None, 300)];
    let three = [early[0].clone(), early[1].clone(), ordered(3, None, 300)];
    assert_eq!(first_error(limits, &three), Some(RecvError::BufferFull));

    let mut recv = RecvState::new(limits, F);
    for f in early {
        recv.on_frame(f, 300).unwrap();
    }
    assert!(recv.buffered() >= 600 && recv.ready.is_empty());
    recv.on_frame(ordered(0, None, 300), 300).unwrap();
    assert_eq!((recv.buffered(), recv.ready.len()), (0, 3));
}
