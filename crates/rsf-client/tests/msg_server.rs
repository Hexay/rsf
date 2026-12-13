//! Round trip against rsf-server's writers: the real server in-process on loopback, one headless
//! client through join, wake, walk, hold, an item move, chat, a craft, death and respawn. Every
//! RPC and console command the server wrote must read to the last byte.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

use rsf_client::inventory::{BELT, MAIN};
use rsf_client::msg::{Event, census};
use rsf_client::msg::send::{Call, Command};
use rsf_client::msg::session::Stats;
use rsf_client::{Client, ClientOptions, DevAuth};
use rsf_server::conn::auth::DevAuth as ServerDevAuth;
use rsf_server::testing::{write_synthetic_map, write_synthetic_truth};
use rsf_server::{RunningServer, ServerConfig};

const USER: u64 = 76_561_198_000_000_303;
const STONE_HATCHET: i32 = -1_252_059_217;

fn kind(event: &Event) -> String {
    let text = format!("{event:?}");
    let mut parts = text.split(['(', ')', '{', ' ', '"']).filter(|p| !p.is_empty());
    match (parts.next(), parts.next()) {
        (Some(family), Some(variant)) => format!("{family}.{variant}"),
        (Some(family), None) => family.to_owned(),
        _ => text,
    }
}

async fn session(addr: std::net::SocketAddr) -> (Stats, BTreeMap<String, u32>, HashMap<u32, u64>) {
    let auth = Box::new(DevAuth { userid: USER, username: "msg".into() });
    let mut c = Client::join(addr, auth, ClientOptions::default()).await.unwrap();
    assert!(!c.session().own.loading, "FinishLoading reached the session");
    c.wake(Duration::from_secs(5)).await.unwrap();
    c.walk(2.0).await.unwrap();

    let belt = c.inventory().items(BELT);
    if let Some(first) = belt.first() {
        c.hold(first.0, Duration::from_secs(1)).await.unwrap();
    }
    if let (Some(item), Some(main)) = (belt.get(1), c.inventory().container_uid(MAIN)) {
        c.call(c.cache.own_player().unwrap().id, &Call::MoveItem { item: item.0, container: main, slot: 0, amount: 0 }).unwrap();
    }
    let own = c.cache.own_player().unwrap().id;
    c.call(own, &Call::RequestRespawnInformation).unwrap();
    c.command(&Command::Chat("hello".into())).unwrap();
    c.command(&Command::CraftAdd { item: STONE_HATCHET, amount: 1, skin: 0, up_to: false, attachment: 0 }).unwrap();
    c.idle(Duration::from_secs(1)).await.unwrap();
    c.command(&Command::Kill).unwrap();
    c.idle(Duration::from_secs(1)).await.unwrap();
    c.command(&Command::Respawn).unwrap();
    c.idle(Duration::from_secs(2)).await.unwrap();

    let mut kinds = BTreeMap::new();
    for envelope in c.drain_events() {
        *kinds.entry(kind(&envelope.event)).or_default() += 1;
    }
    let stats = c.session().stats;
    let unknown = c.session().unknown.clone();
    assert!(c.session().last_error.is_none(), "{:?}", c.session().last_error);
    c.disconnect().await.unwrap();
    (stats, kinds, unknown)
}

/// Gotcha: the synthetic truth pools few names, and rsf-server sends an unpooled name as id 0.
fn pool_census_names(stringpool: &Path) {
    let mut pool: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(stringpool).unwrap()).unwrap();
    let by_name = pool["byName"].as_object_mut().unwrap();
    for named in census().names() {
        by_name.entry(named.name.to_lowercase()).or_insert(named.id.into());
    }
    std::fs::write(stringpool, pool.to_string()).unwrap();
}

#[test]
fn server_written_messages_read_back() {
    let dir = std::env::temp_dir().join(format!("rsf-msg-server-{}", std::process::id()));
    let map = write_synthetic_map(&dir, 1000, 777).unwrap();
    let mut cfg = ServerConfig::new(map);
    cfg.truth = write_synthetic_truth(&dir.join("truth")).unwrap();
    pool_census_names(&cfg.truth.join("stringpool.json"));
    cfg.colliders = None;
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.query = false;
    let server = RunningServer::spawn(cfg, Box::new(ServerDevAuth::default())).unwrap();
    let addr = server.local_addr();

    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (stats, kinds, unknown) = rt.block_on(async { tokio::time::timeout(Duration::from_secs(40), session(addr)).await.expect("the session within 40 s") });
    server.shutdown().unwrap();
    std::fs::remove_dir_all(dir).unwrap();

    println!("msg server: {} rpc messages, {} typed, {} layout, {} unknown, {} errors, {} event kinds", stats.rpcs, stats.typed, stats.layout, stats.unknown, stats.errors, kinds.len());
    println!("msg server kinds: {kinds:?}");
    assert_eq!(stats.errors, 0, "{kinds:?}");
    assert_eq!(stats.unknown, 0, "name ids the census does not hold: {unknown:?}");
    assert!(stats.typed > 0);
}
