use crate::{Direction, MessageType, NetError, NetReader, NetWriter, Packet, sanitize};

#[test]
fn wire_ids_and_encryption_table() {
    assert_eq!(MessageType::ALL.len(), 29);
    assert_eq!(MessageType::Entities.wire(), 145);
    assert_eq!(MessageType::PackedSyncVar.wire(), 168);
    assert_eq!(
        MessageType::from_wire(157),
        Some(MessageType::RequestUserInformation)
    );
    assert_eq!(MessageType::from_wire(139), None);
    assert_eq!(MessageType::from_wire(169), None);
    assert_eq!(MessageType::from_name("World"), Some(MessageType::World));
    assert!(MessageType::Entities.is_encrypted());
    assert!(!MessageType::Approved.is_encrypted());
    assert!(!MessageType::World.is_encrypted());
    // Table says true, BaseNetwork skips type >= 28.
    assert!(!MessageType::PackedSyncVar.is_encrypted());
    assert!(MessageType::SyncVar.is_encrypted());
}

#[test]
fn primitives_are_little_endian() -> Result<(), NetError> {
    let mut w = NetWriter::new(MessageType::Tick);
    w.u16(0x0201).i32(-2).u64(1).f32(1.0).bool(true);
    let b = w.finish();
    assert_eq!(b[..7], [155, 0x01, 0x02, 0xfe, 0xff, 0xff, 0xff]);
    let mut r = NetReader::packet(&b, MessageType::Tick)?;
    assert_eq!(r.u16()?, 0x0201);
    assert_eq!(r.i32()?, -2);
    assert_eq!(r.u64()?, 1);
    assert_eq!(r.f32()?, 1.0);
    assert!(r.bool()?);
    r.finish()
}

#[test]
fn nonzero_bool_is_true() -> Result<(), NetError> {
    assert!(NetReader::new(&[7]).bool()?);
    Ok(())
}

#[test]
fn short_reads_fail() {
    let mut r = NetReader::new(&[1, 2, 3]);
    assert_eq!(r.u32(), Err(NetError::EndOfPacket { at: 0, need: 4 }));
}

#[test]
fn string_lengths() -> Result<(), NetError> {
    assert_eq!(NetReader::new(&[0, 0, 0, 0]).string()?, "");
    let mut w = NetWriter::new(MessageType::ConsoleMessage);
    w.string("");
    assert_eq!(w.finish(), [151, 0, 0, 0, 0]);
    assert_eq!(
        NetReader::new(&[5, 0, 0, 0, b'a']).string(),
        Err(NetError::LengthExceedsRemaining {
            len: 5,
            remaining: 1
        })
    );
    assert_eq!(
        NetReader::new(&[0xff, 0xff, 0xff, 0x7f]).string(),
        Err(NetError::LengthTooLarge {
            len: 0x7fff_ffff,
            max: crate::STRING_BUFFER
        })
    );
    assert_eq!(
        NetReader::new(&[3, 0, 0, 0, 0xff, 0xfe, 0xc0]).string_raw(8)?,
        "\u{fffd}\u{fffd}\u{fffd}"
    );
    Ok(())
}

#[test]
fn string_raw_over_max_is_rejected() {
    // The game returns "" here without consuming the body, desyncing every later field.
    assert_eq!(
        NetReader::new(&[3, 0, 0, 0, b'a', b'b', b'c']).string_raw(2),
        Err(NetError::LengthTooLarge { len: 3, max: 2 })
    );
}

#[test]
fn bytes_with_size_limits() -> Result<(), NetError> {
    assert_eq!(
        NetReader::new(&[2, 0, 0, 0, 9, 8]).bytes_with_size(2)?,
        [9, 8]
    );
    assert!(
        NetReader::new(&[3, 0, 0, 0, 9, 8, 7])
            .bytes_with_size(2)
            .is_err()
    );
    let mut w = NetWriter::new(MessageType::EAC);
    w.bytes_with_size(&vec![0; crate::MAX_WRITE_BYTES + 1]);
    assert_eq!(w.finish(), [162, 0, 0, 0, 0]);
    Ok(())
}

#[test]
fn trailing_bytes_are_rejected() {
    assert_eq!(
        Packet::decode(Direction::ServerToClient, &[159, 1, 0, 0, 0, 0]),
        Err(NetError::TrailingBytes(1))
    );
}

#[test]
fn unknown_and_unhandled() {
    assert_eq!(
        Packet::decode(Direction::ServerToClient, &[19]),
        Err(NetError::UnknownId(19))
    );
    assert_eq!(
        Packet::decode(Direction::ServerToClient, &[]),
        Err(NetError::EmptyPacket)
    );
    // GroupEnter is never sent by a client: the server kicks "Sent Unhandled Message".
    assert_eq!(
        Packet::decode(Direction::ClientToServer, &[159, 1, 0, 0, 0]),
        Err(NetError::Unhandled(MessageType::GroupEnter))
    );
    assert_eq!(
        Packet::decode(Direction::ServerToClient, &[155]),
        Err(NetError::Unhandled(MessageType::Tick))
    );
}

#[test]
fn wrong_type_for_payload() {
    use crate::{GroupEnter, Payload};
    assert_eq!(
        GroupEnter::decode(&[160, 1, 0, 0, 0]),
        Err(NetError::WrongType {
            expected: MessageType::GroupEnter,
            got: MessageType::GroupLeave
        })
    );
}

#[test]
fn sanitize_matches_string_internal() {
    assert_eq!(sanitize("a\tb\nc", 10, false), "a b c");
    assert_eq!(sanitize("a\tb\nc", 10, true), "a b\nc");
    assert_eq!(sanitize("abcdef", 3, false), "abc");
    // U+1F600 is two UTF-16 units: max counts units, not chars.
    assert_eq!(sanitize("a\u{1F600}", 2, false), "a");
}
