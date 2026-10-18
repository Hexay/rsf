use rsf_proto::generated::global::PlayerTick;
use rsf_proto::generated::unityengine::Vector3;

use super::{golden, s};
use crate::{
    ConsoleCommandC2S, ConsoleCommandS2C, ConsoleMessage, Direction, DisconnectReason, Eac,
    NetError, Packet, Payload, Tick, TickStream, VoiceDataC2S, VoiceDataS2C,
};

#[test]
fn console_strings() -> Result<(), NetError> {
    let mut wire = vec![151];
    wire.extend(s("ok"));
    golden(&ConsoleMessage("ok".into()), &wire)?;
    let mut wire = vec![152];
    wire.extend(s("chat.add 0 \"hi\""));
    golden(&ConsoleCommandS2C("chat.add 0 \"hi\"".into()), &wire)?;
    golden(&ConsoleCommandC2S("chat.add 0 \"hi\"".into()), &wire)?;
    let mut wire = vec![154];
    wire.extend(s("Kicked"));
    golden(&DisconnectReason("Kicked".into()), &wire)
}

#[test]
fn console_command_dispatch_depends_on_direction() -> Result<(), NetError> {
    let b = ConsoleCommandC2S("status".into()).encode()?;
    assert!(matches!(
        Packet::decode(Direction::ClientToServer, &b)?,
        Packet::ConsoleCommandC2S(_)
    ));
    assert!(matches!(
        Packet::decode(Direction::ServerToClient, &b)?,
        Packet::ConsoleCommandS2C(_)
    ));
    Ok(())
}

#[test]
fn oversized_client_command_is_dropped() -> Result<(), NetError> {
    let b = ConsoleCommandC2S("x".repeat(100_001)).encode()?;
    assert_eq!(
        ConsoleCommandC2S::decode(&b),
        Err(NetError::Rejected("Dropping client command due to size"))
    );
    Ok(())
}

#[test]
fn voice_both_directions() -> Result<(), NetError> {
    golden(&VoiceDataC2S(vec![1, 2]), &[161, 2, 0, 0, 0, 1, 2])?;
    golden(
        &VoiceDataS2C {
            entity: 3,
            data: vec![1],
        },
        &[161, 3, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1],
    )
}

#[test]
fn eac_blob() -> Result<(), NetError> {
    golden(&Eac(vec![5]), &[162, 1, 0, 0, 0, 5])
}

fn tick(x: f32) -> PlayerTick {
    PlayerTick {
        input_state: Some(Box::default()),
        model_state: Some(Box::default()),
        position: Vector3 { x, y: 0.0, z: 0.0 },
        ..Default::default()
    }
}

#[test]
fn tick_stream_round_trips_deltas() -> Result<(), NetError> {
    let (mut client, mut server) = (TickStream::default(), TickStream::default());
    for x in [1.0, 1.0, 2.0] {
        let t = tick(x);
        let b = client.encode(&t)?;
        assert_eq!(b[0], 155);
        assert_eq!(server.decode(&b)?, t);
    }
    // An unchanged position is not resent.
    let same = Tick::encode(&tick(2.0), Some(&tick(2.0)))?;
    let moved = Tick::encode(&tick(3.0), Some(&tick(2.0)))?;
    assert!(same.len() < moved.len());
    assert!(matches!(
        Packet::decode(Direction::ClientToServer, &same)?,
        Packet::Tick(_)
    ));
    Ok(())
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or_else(|e| panic!("{s}: {e}")))
        .collect()
}

/// A real RustClient.exe session's first two ticks: the first is a full `Serialize` (no
/// guideValid/activeItem/parentID), the next a delta that always writes them.
#[test]
fn real_client_first_tick_is_a_full_serialize() -> Result<(), NetError> {
    for pair in [
        // out/tap/25675327-realclient/tap.jsonl lines 38337, 38348 (vanilla server)
        [
            "9b0a071205156eab9b43120f0d8ae39642155c73b13f1dc0b6a4c2229400520a0dcc254fbd1d23ac7f3f580da501e96a7f3f320f0da90d974215e4cec93f1d1f78a3c2400d",
            "9b0a00120515ca60b13f229500520a0d8bcc05bd1d07dd7f3f900100a501239e7f3f2800320f0d943d97421554bac93f1d3482a3c23800402a",
        ],
        // out/capdiff/realclient.jsonl lines 823, 824 (rsf-server)
        [
            "9b0a0012051540edd341228f0052051d0000803f580da501367a793f320f0d339c4b3e154f72d5411db75f183f401f",
            "9b0a00228900900100a501206b7c3f2800320f0dd69f4b3e155272d5411d2c61183f3800403a",
        ],
    ] {
        let (first, second) = (unhex(pair[0]), unhex(pair[1]));
        let mut server = TickStream::default();
        let a = server.decode(&first)?;
        let b = server.decode(&second)?;
        assert_eq!(Tick::encode(&a, None)?, first);
        assert_eq!(Tick::encode(&b, Some(&a))?, second);
        let mut client = TickStream::default();
        assert_eq!(client.encode(&a)?, first);
        assert_eq!(client.encode(&b)?, second);
    }
    Ok(())
}
