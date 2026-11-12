use rsf_net::{
    Approved, MessageType, Packet, QueueUpdate, Ready, RequestUserInformation, WorldData,
};
use rsf_proto::generated::protobuf::{Approval, PrefabData, WorldMessage};

use super::*;

fn creds() -> Credentials {
    Credentials {
        userid: 0x0110_0001_0000_0042,
        username: "bot".into(),
        token: (0..40).collect(),
    }
}

fn approved(transfer: bool, encryption: u32) -> Packet {
    Packet::Approved(Box::new(Approved(Approval {
        level: Some("Procedural Map".into()),
        level_seed: 1,
        level_size: 1000,
        encryption,
        level_transfer: transfer,
        ..Approval::default()
    })))
}

fn world(status: WorldMessageMessageType, prefabs: usize) -> Packet {
    Packet::WorldData(Box::new(WorldData(WorldMessage {
        status,
        prefabs: vec![PrefabData::default(); prefabs],
        paths: vec![],
    })))
}

/// ServerMgr.OnGiveUserInformation read order (research/08 §3 step 2), byte by byte.
#[test]
fn user_information_wire_layout() {
    let h = Handshake::new(creds(), JoinOptions::default());
    let mut want = vec![MessageType::GiveUserInformation.wire(), 228];
    want.extend(0x0110_0001_0000_0042u64.to_le_bytes());
    want.extend(2635u32.to_le_bytes());
    for s in ["windows", "bot", ""] {
        want.extend((s.len() as u32).to_le_bytes());
        want.extend(s.as_bytes());
    }
    want.extend(40u32.to_le_bytes());
    want.extend(0..40u8);
    want.extend(0u32.to_le_bytes());
    want.extend(0u32.to_le_bytes());
    want.extend(i32::MAX.to_le_bytes());
    want.extend(i64::from(i32::MAX).to_le_bytes());
    want.extend(2u32.to_le_bytes());
    want.extend(b"en");
    let got = h.user_information().encode().unwrap();
    assert_eq!(got, want);
    assert_eq!(
        GiveUserInformation::decode(&got).unwrap(),
        h.user_information()
    );
}

#[test]
fn full_join_with_world_transfer() {
    let mut h = Handshake::new(creds(), JoinOptions::default());
    let out = h
        .on_packet(&Packet::RequestUserInformation(Box::new(
            RequestUserInformation,
        )))
        .unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0][0], MessageType::GiveUserInformation.wire());
    assert_eq!(h.phase, Phase::Authenticating);

    let q = Packet::QueueUpdate(Box::new(QueueUpdate {
        queued: 3,
        position: 2,
    }));
    assert!(h.on_packet(&q).unwrap().is_empty());
    assert_eq!(h.phase, Phase::Queued { position: 2 });

    let out = h.on_packet(&approved(true, 0)).unwrap();
    assert_eq!(out, vec![vec![MessageType::World.wire(), 1, 0, 0, 0]]);
    assert_eq!(h.phase, Phase::LoadingWorld);

    assert!(
        h.on_packet(&world(WorldMessageMessageType::Receive, 100))
            .unwrap()
            .is_empty()
    );
    let out = h
        .on_packet(&world(WorldMessageMessageType::Done, 7))
        .unwrap();
    assert_eq!(h.world_prefabs, 107);
    assert_eq!(h.phase, Phase::Spawning);
    let ready = Ready::decode(&out[0]).unwrap();
    assert!(!ready.0.global_networking);

    h.finished_loading();
    assert_eq!(h.phase, Phase::InGame);
}

#[test]
fn ready_right_after_approved_without_transfer() {
    let mut h = Handshake::new(creds(), JoinOptions::default());
    h.phase = Phase::Authenticating;
    let out = h.on_packet(&approved(false, 0)).unwrap();
    assert_eq!(out[0][0], MessageType::Ready.wire());
    assert_eq!(h.phase, Phase::Spawning);
}

#[test]
fn rejects_encryption_and_out_of_order() {
    let mut h = Handshake::new(creds(), JoinOptions::default());
    assert!(h.on_packet(&approved(false, 0)).is_err());
    h.phase = Phase::Authenticating;
    assert!(matches!(
        h.on_packet(&approved(false, 1)),
        Err(ClientError::Protocol(_))
    ));
}

#[test]
fn god_rides_client_ready_info() {
    let info = |god| {
        let h = Handshake::new(creds(), JoinOptions { god, ..JoinOptions::default() });
        h.ready().0.client_info.iter().map(|i| (i.name.clone().unwrap_or_default(), i.value.clone().unwrap_or_default())).collect::<Vec<_>>()
    };
    assert!(!info(false).iter().any(|(n, _)| n == "global.god"));
    assert!(info(true).contains(&("global.god".into(), "True".into())));
}
