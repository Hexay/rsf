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
    let same = Tick::encode(&tick(2.0), &tick(2.0))?;
    let moved = Tick::encode(&tick(3.0), &tick(2.0))?;
    assert!(same.len() < moved.len());
    assert!(matches!(
        Packet::decode(Direction::ClientToServer, &same)?,
        Packet::Tick(_)
    ));
    Ok(())
}
