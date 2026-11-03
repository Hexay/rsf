//! `NetRead` on inbound RPC arguments: which reads throw and which yield a default.

use crate::{BYTES_MAX, NetError, NetReader};

fn with_len(len: u32, body: &[u8]) -> Vec<u8> {
    let mut v = len.to_le_bytes().to_vec();
    v.extend(body);
    v
}

#[test]
fn string_fails_only_on_a_short_length() -> Result<(), NetError> {
    assert!(NetReader::new(&[4, 0, 0]).game_string(256).is_err());
    let mut r = NetReader::new(&[0xff, 0xff, 0xff, 0x7f, b'j', b'u', b'n', b'k']);
    assert_eq!(r.game_string(256)?, "", "over the buffer: body unread");
    assert_eq!(r.remaining(), 4);
    let overrun = with_len(9, b"1234");
    let mut r = NetReader::new(&overrun);
    assert_eq!(r.game_string(256)?, "", "past the end: rest consumed");
    assert_eq!(r.remaining(), 0);
    let text = with_len(6, b"ab\ncd\xff");
    assert_eq!(NetReader::new(&text).game_string(4)?, "ab c", "control → space, max UTF-16 units");
    Ok(())
}

#[test]
fn blobs_and_varints() -> Result<(), NetError> {
    let overrun = with_len(9, b"1234");
    let mut r = NetReader::new(&overrun);
    assert_eq!(r.game_bytes(BYTES_MAX)?, None);
    assert_eq!(r.remaining(), 4, "an overrunning blob stays unread");
    let mut r = NetReader::new(&overrun);
    assert_eq!(r.game_temp_bytes()?, None);
    assert_eq!(r.remaining(), 0, "Read clips and consumes");
    assert_eq!(NetReader::new(&[0xac, 0x02]).var_u32()?, 300);
    assert!(NetReader::new(&[0x80]).var_u32().is_err(), "ended too early");
    assert!(NetReader::new(&[0xff, 0xff, 0xff, 0xff, 0x1f]).var_u32().is_err(), "over 32 bits");
    Ok(())
}
