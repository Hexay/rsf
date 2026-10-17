use crate::generated::global::{InputMessage, ItemId, ModelState, NetworkableId, PlayerTick};
use crate::generated::protobuf::{AppCameraRays, Item, ItemOwnershipAmount};
use crate::generated::unityengine::Vector3;
use crate::{DecodeError, EncodeError, Limits, Message, Reader, Writer};

fn reader(b: &[u8]) -> Reader<'_> {
    Reader::new(b, Limits::NONE)
}

#[test]
fn u32_varints_allow_only_four_payload_bits_in_the_fifth_byte() {
    assert_eq!(
        reader(&[0xff, 0xff, 0xff, 0xff, 0x0f]).read_u32(),
        Ok(u32::MAX)
    );
    assert_eq!(
        reader(&[0xff, 0xff, 0xff, 0xff, 0x10]).read_u32(),
        Err(DecodeError::Varint32Overflow)
    );
    assert_eq!(
        reader(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00]).read_u32(),
        Err(DecodeError::Varint32Overflow)
    );
    assert_eq!(reader(&[0x80]).read_u32(), Err(DecodeError::EndOfStream));
}

#[test]
fn u64_varints_allow_only_one_bit_in_the_tenth_byte() {
    let mut max = [0xffu8; 10];
    max[9] = 1;
    assert_eq!(reader(&max).read_u64(), Ok(u64::MAX));
    max[9] = 2;
    assert_eq!(reader(&max).read_u64(), Err(DecodeError::Varint64Overflow));
}

#[test]
fn bools_must_be_zero_or_one() {
    assert_eq!(reader(&[1]).read_bool(), Ok(true));
    assert_eq!(reader(&[2]).read_bool(), Err(DecodeError::InvalidBool));
}

#[test]
fn strings_decode_lossily_and_lengths_are_bounded() {
    assert_eq!(
        reader(&[2, 0xff, b'a']).read_string().as_deref(),
        Ok("\u{fffd}a")
    );
    assert_eq!(
        reader(&[3, b'a']).read_string(),
        Err(DecodeError::LengthExceedsRemaining)
    );
}

#[test]
fn keys_from_field_16_span_two_bytes() {
    let mut r = reader(&[0x01]);
    assert_eq!(r.read_key(0xa2).map(|k| (k.field, k.wire)), Ok((20, 2)));
    assert_eq!(
        reader(&[]).skip(crate::Key { field: 1, wire: 3 }),
        Err(DecodeError::UnknownWireType(3))
    );
}

#[test]
fn short_lengths_are_padded_to_the_reserved_width() {
    for (width, expect) in [
        (1, vec![3]),
        (2, vec![0x83, 0x00]),
        (5, vec![0x83, 0x80, 0x80, 0x80, 0x00]),
    ] {
        let mut w = Writer::new();
        let r = w.begin(width);
        w.tag(&[1, 2, 3]);
        assert_eq!(w.end(r, "f"), Ok(()));
        assert_eq!(&w.as_bytes()[..width], expect.as_slice());
    }
    let mut w = Writer::new();
    let r = w.begin(1);
    w.tag(&[0; 128]);
    assert_eq!(w.end(r, "f"), Err(EncodeError::ReserveOverflow("f")));
}

fn tick() -> PlayerTick {
    PlayerTick {
        input_state: Some(Box::new(InputMessage {
            buttons: 5,
            ..Default::default()
        })),
        position: Vector3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        model_state: Some(Box::default()),
        active_item: ItemId(7),
        delta_ms: 16,
        ..Default::default()
    }
}

#[test]
fn player_tick_round_trips_with_a_two_byte_model_state_prefix()
-> Result<(), Box<dyn std::error::Error>> {
    let t = tick();
    let bytes = t.to_bytes()?;
    assert_eq!(&bytes[..4], &[0x0a, 0x02, 0x08, 0x05]);
    let model = bytes.windows(3).position(|w| w == [0x22, 0x80, 0x00]);
    assert!(
        model.is_some(),
        "empty modelState must be written as 22 80 00: {bytes:02x?}"
    );
    assert_eq!(PlayerTick::decode(&bytes, Limits::rpc())?, t);
    Ok(())
}

#[test]
fn required_fields_must_be_set() {
    let t = PlayerTick {
        input_state: None,
        ..tick()
    };
    assert_eq!(
        t.to_bytes(),
        Err(EncodeError::RequiredMissing("inputState"))
    );
}

#[test]
fn player_tick_delta_writes_changes_and_always_fields_then_merges_back()
-> Result<(), Box<dyn std::error::Error>> {
    let prev = tick();
    let mut cur = tick();
    cur.position.y = 9.0;
    let bytes = cur.to_bytes_delta(&prev)?;
    // inputState (unchanged: empty), position (only y), modelState (only its always-written guideValid),
    // then activeItem and parentID, which deltas always write.
    let model = [0x22, 0x83, 0x00, 0x90, 0x01, 0x00];
    let expect = [
        &[0x0a, 0x00, 0x12, 0x05, 0x15][..],
        &9.0f32.to_le_bytes(),
        &model,
        &[0x28, 0x07, 0x38, 0x00],
    ]
    .concat();
    assert_eq!(bytes, expect);
    let mut base = prev.clone();
    base.merge_delta(&bytes, Limits::rpc())?;
    assert_eq!(base, cur);
    Ok(())
}

#[test]
fn a_full_decode_resets_vector3_but_a_delta_merge_keeps_absent_components()
-> Result<(), Box<dyn std::error::Error>> {
    let only_x = [0x12, 0x05, 0x0d, 0, 0, 0x80, 0x3f];
    let mut t = tick();
    t.merge_delta(&only_x, Limits::NONE)?;
    assert_eq!(
        t.position,
        Vector3 {
            x: 1.0,
            y: 2.0,
            z: 3.0
        }
    );
    let mut r = Reader::new(&only_x, Limits::NONE);
    crate::merge_stream(&mut t, &mut r, false)?;
    assert_eq!(
        t.position,
        Vector3 {
            x: 1.0,
            y: 0.0,
            z: 0.0
        }
    );
    Ok(())
}

#[test]
fn rpc_limits_enforce_order_finiteness_and_budget() {
    let descending = [0x40, 0x01, 0x28, 0x01];
    assert!(PlayerTick::decode(&descending, Limits::NONE).is_ok());
    assert!(matches!(
        PlayerTick::decode(&descending, Limits::rpc()),
        Err(DecodeError::FieldOrder {
            previous: 8,
            received: 5,
            ..
        })
    ));
    let nan = [0x12, 0x05, 0x0d, 0, 0, 0xc0, 0x7f];
    assert_eq!(
        PlayerTick::decode(&nan, Limits::rpc()),
        Err(DecodeError::NonFinite)
    );
    let tight = Limits {
        field_ops: Some(1),
        ..Limits::NONE
    };
    assert!(matches!(
        PlayerTick::decode(&[0x28, 1, 0x40, 1], tight),
        Err(DecodeError::FieldBudget { limit: 1, .. })
    ));
}

#[test]
fn unity_vectors_below_epsilon_count_as_default() -> Result<(), EncodeError> {
    let t = PlayerTick {
        position: Vector3 {
            x: 1e-6,
            y: 0.0,
            z: 0.0,
        },
        ..tick()
    };
    assert!(!t.to_bytes()?.windows(2).any(|w| w == [0x12, 0x05]));
    Ok(())
}

#[test]
fn a_wrong_wire_type_on_a_field_from_16_up_is_neither_read_nor_skipped() -> Result<(), DecodeError>
{
    // skinid (16, varint) sent as fixed32: the game parses its 4 payload bytes as further keys.
    let bytes = [0x85, 0x01, 0x08, 0x2a, 0x10, 0x03];
    let mut r = Reader::new(&bytes, Limits::NONE);
    let mut item = Item::default();
    crate::merge_stream(&mut item, &mut r, false)?;
    assert_eq!(
        (item.skinid, item.uid, item.itemid, r.unknown_fields),
        (0, ItemId(42), 3, 1)
    );
    Ok(())
}

#[test]
fn repeated_messages_are_delta_encoded_against_themselves() -> Result<(), EncodeError> {
    let item = Item {
        ownership: vec![ItemOwnershipAmount {
            amount: 3,
            ..Default::default()
        }],
        ..Default::default()
    };
    let element = |b: &[u8]| {
        b.windows(2)
            .position(|w| w == [0xa2, 0x01])
            .map(|i| b[i + 2..i + 7].to_vec())
    };
    assert_eq!(
        element(&item.to_bytes()?),
        Some(vec![0x82, 0x80, 0x80, 0x80, 0x00])
    );
    // ItemOwnershipAmount has only `changed` fields, so diffing an element against itself writes nothing.
    assert_eq!(
        element(&item.to_bytes_delta(&Item::default())?),
        Some(vec![0x80, 0x80, 0x80, 0x80, 0x00])
    );
    Ok(())
}

/// Captured from a vanilla Entities packet (out/tap, 2026-10-17): the C# writer emits username (3)
/// before reason (1) and amount (2); the schema's `emit` order reproduces it.
#[test]
fn writes_follow_the_game_serializer_order_not_field_numbers()
-> Result<(), Box<dyn std::error::Error>> {
    let game = b"\x1a\x04yaxe\x0a\x0eownership.born\x10\x01";
    let v = ItemOwnershipAmount::decode(game, Limits::NONE)?;
    assert_eq!(v.username.as_deref(), Some("yaxe"));
    assert_eq!((v.reason.as_deref(), v.amount), (Some("ownership.born"), 1));
    assert_eq!(v.to_bytes()?, game);
    assert_eq!(v.to_bytes_delta(&ItemOwnershipAmount::default())?, game);
    Ok(())
}

#[test]
fn proto2_defaults_apply_on_full_decode_and_gate_serialize()
-> Result<(), Box<dyn std::error::Error>> {
    let only_ray_data = [0x1a, 0x00];
    let decoded = AppCameraRays::decode(&only_ray_data, Limits::NONE)?;
    assert_eq!(decoded.time_of_day, 1.0);
    assert_eq!(
        decoded.to_bytes()?,
        only_ray_data,
        "timeOfDay at its default 1 is not written"
    );
    let zeroed = AppCameraRays {
        ray_data: Some(Vec::new()),
        ..Default::default()
    };
    assert_eq!(
        zeroed.to_bytes()?,
        [0x1a, 0x00, 0x35, 0, 0, 0, 0],
        "a zero timeOfDay differs from the default"
    );
    Ok(())
}

#[test]
fn ids_are_plain_varints() -> Result<(), EncodeError> {
    let t = PlayerTick {
        parent_id: NetworkableId(300),
        ..tick()
    };
    assert!(t.to_bytes()?.windows(3).any(|w| w == [0x38, 0xac, 0x02]));
    let _ = ModelState::default();
    Ok(())
}
