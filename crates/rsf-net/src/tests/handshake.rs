use rsf_proto::DecodeError;
use rsf_proto::generated::protobuf::{
    Approval, ClientReady, ClientReadyClientInfo, WorldMessage, WorldMessageMessageType,
};

use super::{golden, hex, s};
use crate::{
    Approved, ConsoleReplicatedVars, GiveUserInformation, NetError, PROTOCOL, Payload, QueueUpdate,
    Ready, RequestUserInformation, WorldData, WorldRequest,
};

#[test]
fn request_user_information_is_empty() -> Result<(), NetError> {
    golden(&RequestUserInformation, &[157])?;
    assert_eq!(
        RequestUserInformation::decode(&[157, 0]),
        Err(NetError::TrailingBytes(1))
    );
    Ok(())
}

fn user_info() -> GiveUserInformation {
    GiveUserInformation {
        userid: 76561198000000000,
        protocol: PROTOCOL,
        os: "windows".into(),
        username: "bob".into(),
        branch: String::new(),
        token: vec![0xAB; 3],
        anticheat_id: String::new(),
        anticheat_token: String::new(),
        client_changeset: 167781,
        client_build_time: 1_700_000_000,
        language: "en".into(),
    }
}

fn user_info_wire() -> Vec<u8> {
    let mut b = vec![158, 228];
    b.extend_from_slice(&76561198000000000u64.to_le_bytes());
    b.extend_from_slice(&2635u32.to_le_bytes());
    b.extend(s("windows"));
    b.extend(s("bob"));
    b.extend(s(""));
    b.extend([3, 0, 0, 0, 0xAB, 0xAB, 0xAB]);
    b.extend(s(""));
    b.extend(s(""));
    b.extend_from_slice(&167781i32.to_le_bytes());
    b.extend_from_slice(&1_700_000_000i64.to_le_bytes());
    b.extend(s("en"));
    b
}

#[test]
fn give_user_information_layout() -> Result<(), NetError> {
    golden(&user_info(), &user_info_wire())
}

#[test]
fn give_user_information_rejections() {
    let mut bad_magic = user_info_wire();
    bad_magic[1] = 227;
    assert_eq!(
        GiveUserInformation::decode(&bad_magic),
        Err(NetError::Rejected("Invalid Connection Protocol"))
    );
    let mut v = user_info();
    v.os.clear();
    assert!(matches!(
        v.encode().map(|b| GiveUserInformation::decode(&b)),
        Ok(Err(NetError::Rejected("Invalid OS")))
    ));
    let mut v = user_info();
    v.username = " \t\r\n".into();
    assert!(matches!(
        v.encode().map(|b| GiveUserInformation::decode(&b)),
        Ok(Err(NetError::Rejected("Invalid Username")))
    ));
    let mut v = user_info();
    v.token.clear();
    assert!(matches!(
        v.encode().map(|b| GiveUserInformation::decode(&b)),
        Ok(Err(NetError::Rejected("Invalid Token")))
    ));
    let mut v = user_info();
    v.token = vec![0; 513];
    assert!(matches!(
        v.encode().map(|b| GiveUserInformation::decode(&b)),
        Ok(Err(NetError::LengthTooLarge { len: 513, max: 512 }))
    ));
    let mut v = user_info();
    v.anticheat_id = "x".repeat(129);
    assert!(matches!(
        v.encode().map(|b| GiveUserInformation::decode(&b)),
        Ok(Err(NetError::LengthTooLarge { len: 129, max: 128 }))
    ));
}

#[test]
fn approved_is_an_unprefixed_approval() -> Result<(), NetError> {
    let a = Approved(Approval {
        level: Some("Procedural Map".into()),
        level_seed: 1,
        level_size: 1000,
        encryption: 0,
        ..Default::default()
    });
    // field 2 "Procedural Map", 9 = 1, 10 = 1000 (varint e8 07).
    let mut wire = vec![143, 0x12, 14];
    wire.extend_from_slice(b"Procedural Map");
    wire.extend([0x48, 1, 0x50, 0xe8, 0x07]);
    golden(&a, &wire)?;
    // `level` is required: the game's Serialize throws.
    assert!(matches!(
        Approved(Approval::default()).encode(),
        Err(NetError::Encode(_))
    ));
    Ok(())
}

#[test]
fn ready_round_trips_and_applies_rpc_limits() -> Result<(), NetError> {
    let r = Ready(ClientReady {
        client_info: vec![ClientReadyClientInfo {
            name: Some("a".into()),
            value: Some("b".into()),
        }],
        global_networking: true,
        party: None,
    });
    let b = r.encode()?;
    assert_eq!(Ready::decode(&b)?, r);
    // Field 2 then field 1: ValidateFieldOrder throws under UseProtoDeserializationLimits.
    assert!(matches!(
        Ready::decode(&hex("90 10 01 0a 00")),
        Err(NetError::Proto(DecodeError::FieldOrder { .. }))
    ));
    Ok(())
}

#[test]
fn ready_repeated_budget_is_512() -> Result<(), NetError> {
    let mut r = Ready::default();
    let info = ClientReadyClientInfo {
        name: Some(String::new()),
        value: Some(String::new()),
    };
    r.0.client_info = vec![info; 513];
    let b = r.encode()?;
    assert!(matches!(
        Ready::decode(&b),
        Err(NetError::Proto(DecodeError::RepeatedBudget))
    ));
    Ok(())
}

#[test]
fn queue_update_layout() -> Result<(), NetError> {
    golden(
        &QueueUpdate {
            queued: 3,
            position: 1,
        },
        &[166, 3, 0, 1, 0],
    )
}

#[test]
fn replicated_vars_layout() -> Result<(), NetError> {
    let v = ConsoleReplicatedVars(vec![("fps.limit".into(), "60".into())]);
    let mut wire = vec![165, 1, 0, 0, 0];
    wire.extend(s("fps.limit"));
    wire.extend(s("60"));
    golden(&v, &wire)?;
    assert_eq!(
        ConsoleReplicatedVars::decode(&[165, 0xff, 0xff, 0xff, 0xff]),
        Err(NetError::Rejected("negative count"))
    );
    assert!(ConsoleReplicatedVars::decode(&[165, 2, 0, 0, 0]).is_err());
    Ok(())
}

#[test]
fn world_request_and_data() -> Result<(), NetError> {
    golden(&WorldRequest(WorldRequest::REQUEST), &[164, 1, 0, 0, 0])?;
    let d = WorldData(WorldMessage {
        status: WorldMessageMessageType(3),
        ..Default::default()
    });
    let b = d.encode()?;
    assert_eq!(b[0], 164);
    assert_eq!(WorldData::decode(&b)?, d);
    Ok(())
}
