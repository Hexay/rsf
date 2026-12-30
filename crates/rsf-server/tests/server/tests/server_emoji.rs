//! Server emoji: the folder's valid pictures are listed and sent, the rest are not; a reset reads the folder again.

use std::path::Path;
use std::time::Duration;

use rsf_deploy::file_storage::{Kind, crc};
use rsf_net::{NetReader, Packet, Payload, RpcMessage};

use super::harness::*;
use super::instant_camera::jpg;
use crate::entity::Networkable;
use crate::sim::Content;
use crate::testing::synthetic_truth;

const USER: u64 = 76561198000000011;
const REQUEST_LIST: u32 = 1_774_681_338;
const REQUEST_DATA: u32 = 2_192_544_725;
const LIST: u32 = 7_400_001;
const DATA: u32 = 7_400_002;

fn png(w: u32) -> Vec<u8> {
    let mut b = vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82];
    b.extend(w.to_be_bytes());
    b.extend(64u32.to_be_bytes());
    b.extend([8, 6, 0, 0, 0, 1, 2, 3, 4]);
    b
}

/// 200 × 200.
fn frog() -> Vec<u8> {
    let mut b = jpg(200);
    b[25..27].copy_from_slice(&200u16.to_be_bytes());
    b
}

fn server(dir: &Path) -> Harness {
    let mut truth = synthetic_truth();
    truth.pool.insert("ClientReceiveEmojiList", LIST);
    truth.pool.insert("ClientReceiveEmojiData", DATA);
    let mut h = Harness::with_content(
        |c| {
            c.cfg_dir = Some(dir.join("cfg"));
            c.blueprints.db = Some(None);
            c.clans.db = Some(None);
            c.player_states = Some(None);
        },
        Content { truth, ..Default::default() },
    );
    h.join(1, USER);
    h
}

fn call(h: &mut Harness, name_id: u32, args: Vec<u8>, reply: u32) -> Option<Vec<u8>> {
    // past the RPC's one call per second
    h.advance(Duration::from_millis(2500));
    let me = crate::teams::find_player(h.sim.world(), USER).unwrap();
    let entity = h.sim.world().get::<Networkable>(me).unwrap().id.0;
    let out = h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap());
    packets(&out, 1).into_iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == reply => Some(r.args),
        _ => None,
    })
}

/// (name, crc, type) as listed, by name.
fn listed(h: &mut Harness) -> Vec<(String, String, String)> {
    let Some(args) = call(h, REQUEST_LIST, Vec::new(), LIST) else { return Vec::new() };
    let mut r = NetReader::new(&args);
    let n = r.i32().unwrap();
    assert_eq!(n % 3, 0);
    let mut all: Vec<_> = (0..n / 3).map(|_| (r.string().unwrap(), r.string().unwrap(), r.string().unwrap())).collect();
    assert_eq!(r.remaining(), 0);
    all.sort();
    all
}

fn picture(h: &mut Harness, name: &str) -> Option<Vec<u8>> {
    let ask = [&u32::try_from(name.len()).unwrap().to_le_bytes(), name.as_bytes()].concat();
    call(h, REQUEST_DATA, ask, DATA)
}

fn row(name: &str, data: &[u8], kind: Kind) -> (String, String, String) {
    (name.into(), crc(data, kind).to_string(), (kind as i32).to_string())
}

#[test]
fn the_folders_valid_pictures_are_listed_and_sent() {
    let dir = std::env::temp_dir().join(format!("rsf-emoji-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let folder = dir.join("serveremoji");
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let mut h = server(&dir);
    assert_eq!(listed(&mut h), [], "an empty folder: no reply");

    let big = [png(64), vec![0; 250_000]].concat();
    for (file, data) in [
        ("duck.png", png(64)),
        ("frog.jpg", frog()),
        ("tall.jpg", jpg(200)),
        ("wide.png", png(257)),
        ("big.png", big),
        ("caps.PNG", png(64)),
        ("notes.txt", b"hello".to_vec()),
    ] {
        std::fs::write(folder.join(file), data).unwrap();
    }
    assert_eq!(listed(&mut h), [], "read once, until a reset");
    crate::console::run_server(h.sim.world_mut(), "server.resetserveremoji");
    assert_eq!(listed(&mut h), [row("duck", &png(64), Kind::Png), row("frog", &frog(), Kind::Jpg)]);

    let got = picture(&mut h, "duck").unwrap();
    let mut r = NetReader::new(&got);
    assert_eq!(r.bytes_with_size(1000).unwrap(), png(64));
    assert_eq!((r.string().unwrap(), r.u32().unwrap(), r.i32().unwrap()), ("duck".into(), crc(&png(64), Kind::Png), 0));
    assert_eq!(picture(&mut h, "wide"), None);
    let _ = std::fs::remove_dir_all(&dir);
}
