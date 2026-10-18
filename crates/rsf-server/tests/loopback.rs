//! The real server (both threads, RakNet over loopback) against a minimal raw rsf-raknet client:
//! handshake → Approved → Ready → own player entity, StartLoading, FinishLoading → one Tick.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use bytes::Bytes;
use rsf_net::{Direction, GiveUserInformation, PROTOCOL, Packet, Payload, Ready, TickStream};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};
use rsf_proto::generated::protobuf::ClientReady;
use rsf_raknet::driver::ClientHandle;
use rsf_raknet::{Config, Event, Priority, Profile, Reliability};
use rsf_server::conn::auth::DevAuth;
use rsf_server::entity::rpc::{FINISH_LOADING, START_LOADING};
use rsf_server::testing::write_synthetic_map;
use rsf_server::{RunningServer, ServerConfig};
use tokio::sync::mpsc::UnboundedReceiver;

const USERID: u64 = 76_561_198_000_000_042;
const SEED: u32 = 31337;

struct Client {
    handle: ClientHandle,
    events: UnboundedReceiver<Event>,
}

impl Client {
    async fn next(&mut self, deadline: Instant) -> Packet {
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let ev = tokio::time::timeout(left, self.events.recv())
                .await
                .expect("timed out")
                .expect("closed");
            match ev {
                Event::Message(b) => return Packet::decode(Direction::ServerToClient, &b).unwrap(),
                Event::Connected { .. } => {}
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    fn send(&self, packet: Vec<u8>) {
        assert!(self.handle.send(
            Bytes::from(packet),
            Reliability::ReliableOrdered,
            0,
            Priority::Normal
        ));
    }
}

#[test]
fn raw_client_joins_over_loopback() {
    let dir = std::env::temp_dir().join(format!("rsf-loopback-{}", std::process::id()));
    let map = write_synthetic_map(&dir, 1000, SEED).unwrap();
    let mut cfg = ServerConfig::new(map);
    cfg.truth = rsf_server::testing::write_synthetic_truth(&dir.join("truth")).unwrap();
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    let server = RunningServer::spawn(cfg, Box::new(DevAuth::default())).unwrap();
    let addr = server.local_addr();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (handle, events) = ClientHandle::connect(addr, Config::new(42, Profile::RUST))
            .await
            .unwrap();
        let mut c = Client { handle, events };
        let deadline = Instant::now() + Duration::from_secs(20);

        assert!(matches!(
            c.next(deadline).await,
            Packet::RequestUserInformation(_)
        ));
        let info = GiveUserInformation {
            userid: USERID,
            protocol: PROTOCOL,
            os: "windows".into(),
            username: "loopback".into(),
            token: vec![1; 8],
            language: "en".into(),
            ..Default::default()
        };
        c.send(info.encode().unwrap());
        let Packet::Approved(a) = c.next(deadline).await else {
            panic!("expected Approved")
        };
        assert_eq!(
            (a.0.level_seed, a.0.level_size, a.0.encryption),
            (SEED, 1000, 0)
        );

        c.send(Ready(ClientReady::default()).encode().unwrap());
        let (mut own, mut start, mut finish) = (None, None, None);
        let mut i = 0usize;
        while finish.is_none() {
            match c.next(deadline).await {
                Packet::Entities(e) if own.is_none() => {
                    let bp = e
                        .entity
                        .base_player
                        .as_ref()
                        .expect("first entity is the player");
                    assert_eq!(bp.userid, USERID);
                    assert!(bp.metabolism.is_some(), "owner snapshot");
                    own = Some((i, e.entity.base_networkable.as_ref().unwrap().uid.0));
                }
                Packet::RpcMessage(r) if r.name_id == START_LOADING => start = Some(i),
                Packet::RpcMessage(r) if r.name_id == FINISH_LOADING => finish = Some(i),
                _ => {}
            }
            i += 1;
        }
        let (own_at, id) = own.expect("own entity");
        assert!(
            own_at < start.unwrap() && start < finish,
            "PlayerInit order"
        );

        let mut ticks = TickStream::default();
        // A spawn sleeps until a just-pressed JUMP (BasePlayer.OnReceiveTick).
        let jump = PlayerTick {
            input_state: Some(Box::new(InputMessage {
                buttons: 0x20,
                ..Default::default()
            })),
            model_state: Some(Box::new(ModelState::default())),
            ..Default::default()
        };
        c.send(ticks.encode(&jump).unwrap());
        let t = PlayerTick {
            input_state: Some(Box::new(InputMessage::default())),
            position: rsf_proto::generated::unityengine::Vector3 {
                x: 1.0,
                y: 6.0,
                z: 2.0,
            },
            model_state: Some(Box::new(ModelState::default())),
            ..Default::default()
        };
        c.send(ticks.encode(&t).unwrap());
        // The owner subscribes to its own group, so the move comes back as EntityPosition.
        loop {
            if let Packet::EntityPosition(p) = c.next(deadline).await {
                assert_eq!((p.id, p.position.x, p.position.z), (id, 1.0, 2.0));
                break;
            }
        }
        c.handle.close();
        c.handle.shutdown().await.unwrap();
    });
    server.shutdown().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
