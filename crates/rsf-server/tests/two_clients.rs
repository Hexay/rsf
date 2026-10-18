//! The M1 CI test: the real server in-process on loopback, two headless rsf-clients with DevAuth
//! (no Steam). Both join (World transfer, Ready, FinishLoading), wake, then A walks while B idles:
//! each must see the other's player, and B must see A's EntityPosition updates move.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use rsf_client::inventory::{BELT, MAIN};
use rsf_client::{CachedEntity, Client, ClientOptions, DevAuth};
use rsf_server::conn::auth::DevAuth as ServerDevAuth;
use rsf_server::testing::{write_synthetic_map, write_synthetic_truth};
use rsf_server::{RunningServer, ServerConfig};

const A: u64 = 76_561_198_000_000_101;
const B: u64 = 76_561_198_000_000_202;
const ROCK_ITEM: i32 = 963_906_841;
const TORCH_ITEM: i32 = 795_236_088;
const ROCK_ENTITY: u32 = 3_940_068_399;

fn player(c: &Client, userid: u64) -> Option<CachedEntity> {
    c.cache
        .players()
        .find(|e| e.player.as_ref().is_some_and(|p| p.userid == userid))
        .cloned()
}

async fn join(addr: std::net::SocketAddr, userid: u64, name: &str) -> Client {
    let auth = Box::new(DevAuth {
        userid,
        username: name.into(),
    });
    Client::join(addr, auth, ClientOptions::default())
        .await
        .unwrap()
}

#[test]
fn two_clients_see_each_other_move() {
    let dir = std::env::temp_dir().join(format!("rsf-two-clients-{}", std::process::id()));
    let map = write_synthetic_map(&dir, 1000, 777).unwrap();
    let mut cfg = ServerConfig::new(map);
    cfg.truth = write_synthetic_truth(&dir.join("truth")).unwrap();
    cfg.colliders = None;
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.query = false;
    let server = RunningServer::spawn(cfg, Box::new(ServerDevAuth::default())).unwrap();
    let addr = server.local_addr();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let run = async {
            let (mut a, mut b) = tokio::join!(join(addr, A, "alice"), join(addr, B, "bob"));
            let (wa, wb) = tokio::join!(
                a.wake(Duration::from_secs(5)),
                b.wake(Duration::from_secs(5))
            );
            wa.unwrap();
            wb.unwrap();
            let a_seen_by_b = player(&b, A).expect("B sees A's player");
            assert!(player(&a, B).is_some(), "A sees B's player");
            let positions_before = b.cache.stats.positions;

            let (walked, idled) = tokio::join!(a.walk(5.0), b.idle(Duration::from_secs(3)));
            walked.unwrap();
            idled.unwrap();

            let a_now = player(&b, A).expect("B still sees A");
            let moved = (a_now.pos.x - a_seen_by_b.pos.x).hypot(a_now.pos.z - a_seen_by_b.pos.z);
            assert!(moved > 4.0, "B saw A walk {moved} m");
            assert!(
                b.cache.stats.positions > positions_before + 10,
                "EntityPosition stream to B: {} -> {}",
                positions_before,
                b.cache.stats.positions
            );
            let own_a = a.cache.own_player().expect("A's own player").clone();
            assert_eq!(own_a.id, a_now.id);

            // M2: A holds its rock (B then sees the held entity) and moves the torch to main.
            let belt = a.inventory().items(BELT);
            assert_eq!(
                belt.iter().map(|i| i.1).collect::<Vec<_>>(),
                [ROCK_ITEM, TORCH_ITEM]
            );
            let (held, idled) = tokio::join!(
                a.hold(belt[0].0, Duration::from_secs(1)),
                b.idle(Duration::from_secs(1))
            );
            held.unwrap();
            idled.unwrap();
            assert!(
                b.cache.find_prefab(ROCK_ENTITY).is_some(),
                "B sees A's held rock"
            );
            let main = a.inventory().container_uid(MAIN).unwrap();
            a.move_item(belt[1].0, main, 0, 0).unwrap();
            a.idle(Duration::from_millis(500)).await.unwrap();
            assert_eq!(
                a.inventory().items(MAIN),
                [(belt[1].0, TORCH_ITEM, 0)],
                "{:?}",
                a.inventory()
            );
            let (ra, rb) = tokio::join!(a.disconnect(), b.disconnect());
            assert!(ra.unwrap().ticks > 0 && rb.unwrap().ticks > 0);
        };
        tokio::time::timeout(Duration::from_secs(40), run)
            .await
            .expect("two-client session within 40 s");
    });
    server.shutdown().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
