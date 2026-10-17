//! The messages each scenario sends both ways, and the check of what arrived.

use rsf_raknet::Reliability;

use crate::ffi;

pub struct Mode {
    pub name: &'static str,
    pub ours: Reliability,
    pub native: i32,
    pub channel: u8,
}

/// Facepunch's three `SendMethod`s, with ordered traffic on two channels.
pub const MODES: [Mode; 4] = [
    Mode {
        name: "unreliable",
        ours: Reliability::Unreliable,
        native: ffi::UNRELIABLE,
        channel: 0,
    },
    Mode {
        name: "reliable",
        ours: Reliability::Reliable,
        native: ffi::RELIABLE,
        channel: 0,
    },
    Mode {
        name: "ordered/0",
        ours: Reliability::ReliableOrdered,
        native: ffi::RELIABLE_ORDERED,
        channel: 0,
    },
    Mode {
        name: "ordered/3",
        ours: Reliability::ReliableOrdered,
        native: ffi::RELIABLE_ORDERED,
        channel: 3,
    },
];
pub const PER_MODE: u16 = 50;
/// Rust app ids are 140 + type; RakNet passes any id it does not own through.
const FIRST_ID: u8 = 140;
const BIG_ID: u8 = 160;
pub const BIG_LEN: usize = 5 << 19;

pub fn message(mode: usize, seq: u16) -> Vec<u8> {
    let mut m = vec![FIRST_ID + mode as u8; 4 + usize::from(seq) * 13 % 400];
    m[1] = mode as u8;
    m[2..4].copy_from_slice(&seq.to_le_bytes());
    m
}

/// Every mode interleaved: `(mode index, message)`.
pub fn schedule() -> impl Iterator<Item = (usize, Vec<u8>)> {
    (0..PER_MODE).flat_map(|seq| (0..MODES.len()).map(move |m| (m, message(m, seq))))
}

/// 2.5 MiB, split into ~1,900 fragments at MTU 1400.
pub fn big() -> Vec<u8> {
    let mut v: Vec<u8> = (0..BIG_LEN).map(|i| (i % 249) as u8).collect();
    v[0] = BIG_ID;
    v
}

fn is_app(m: &[u8]) -> bool {
    m.first().is_some_and(|&id| id >= FIRST_ID)
}

/// Whether every reliable message and the big one have arrived.
pub fn complete<M: AsRef<[u8]>>(got: &[M]) -> bool {
    let reliable = got
        .iter()
        .filter(|m| is_app(m.as_ref()) && m.as_ref()[0] != FIRST_ID && m.as_ref()[0] != BIG_ID);
    reliable.count() >= 3 * usize::from(PER_MODE)
        && got.iter().any(|m| m.as_ref().first() == Some(&BIG_ID))
}

/// Asserts each reliable message arrived once (ordered ones in order) and the big one intact, and
/// that at least `min_unreliable` unreliable ones did. Returns a one-line summary.
pub fn check<M: AsRef<[u8]>>(got: &[M], min_unreliable: usize) -> String {
    let mut seqs: Vec<Vec<u16>> = vec![Vec::new(); MODES.len()];
    let mut bigs = 0;
    for m in got.iter().map(AsRef::as_ref).filter(|m| is_app(m)) {
        if m[0] == BIG_ID {
            assert!(
                m.len() == BIG_LEN && *m == big()[..],
                "big message corrupted ({} bytes)",
                m.len()
            );
            bigs += 1;
            continue;
        }
        let (mode, seq) = (usize::from(m[1]), u16::from_le_bytes([m[2], m[3]]));
        assert_eq!(
            m,
            message(mode, seq),
            "{} #{seq} corrupted",
            MODES[mode].name
        );
        seqs[mode].push(seq);
    }
    assert_eq!(bigs, 1, "the 2.5 MiB message arrived {bigs} times");
    let all: Vec<u16> = (0..PER_MODE).collect();
    let mut summary = format!("big 1/1 ({BIG_LEN} B)");
    for (mode, got) in MODES.iter().zip(&seqs) {
        match mode.ours {
            Reliability::Unreliable => assert!(
                got.len() >= min_unreliable,
                "{}: {} arrived",
                mode.name,
                got.len()
            ),
            Reliability::Reliable => {
                let mut sorted = got.clone();
                sorted.sort_unstable();
                assert_eq!(sorted, all, "{}: each exactly once", mode.name);
            }
            _ => assert_eq!(*got, all, "{}: each exactly once, in order", mode.name),
        }
        summary += &format!(", {} {}/{PER_MODE}", mode.name, got.len());
    }
    summary
}
