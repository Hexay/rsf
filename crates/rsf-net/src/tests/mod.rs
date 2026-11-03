mod codec;
mod console;
mod entities;
mod game_read;
mod handshake;
mod tap;

use std::fmt::Debug;

use crate::{NetError, Payload};

/// Encodes to exactly `wire`, decodes back to `v`.
fn golden<P: Payload + PartialEq + Debug>(v: &P, wire: &[u8]) -> Result<(), NetError> {
    let bytes = v.encode()?;
    assert_eq!(bytes, wire, "encode");
    assert_eq!(&P::decode(wire)?, v, "decode");
    Ok(())
}

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0))
        .collect()
}

/// `String` wire form: u32 LE length + UTF-8.
fn s(v: &str) -> Vec<u8> {
    let mut b = (v.len() as u32).to_le_bytes().to_vec();
    b.extend_from_slice(v.as_bytes());
    b
}
