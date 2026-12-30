//! A carved sculpture: stored and announced, fetched by others, kept through pickup, placing and a restart.

use std::path::Path;
use std::time::Duration;

use rsf_deploy::file_storage::{Kind, crc};
use rsf_deploy::{lz4net, sculpt};
use rsf_net::Packet;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Sculpt;
use rsf_proto::generated::unityengine::Vector3;

use super::building_harness::Builder;
use super::harness::{Harness, packets};
use super::persist::restart_with;
use super::signs_carried::{SIGN, SIGN_ITEM, at_spawn, place, send, sign_content, sign_items};

const REQUEST_FILE: u32 = 7_100_002;
const RECEIVE_FILE: u32 = 7_100_003;
/// The fixture's path is not the stone's.
pub const ICE: [u16; 3] = [32, 40, 32];

/// What a client sends, or the server stores, for `cells` of a sculpture with that net id.
pub fn block([x, y, z]: [u16; 3], cells: &[u8], owner: u64) -> Vec<u8> {
    let bounds = Vector3 { x: x.into(), y: y.into(), z: z.into() };
    let sculpt = Sculpt { bounds, data: Some(cells.to_vec()), owner_id: NetworkableId(owner) };
    lz4net::encode(&rsf_proto::Message::to_bytes(&sculpt).unwrap())
}

pub fn carved() -> Vec<u8> {
    let mut cells = sculpt::full_block(ICE.map(usize::from));
    cells[20_000..21_000].fill(255);
    cells
}

fn sized(data: &[u8]) -> Vec<u8> {
    [&u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

/// The crcs announced for `entity`.
pub fn announced(sent: &[Packet], entity: u64) -> Vec<u32> {
    let of = |p: &Packet| match p {
        Packet::SyncVar(v) if v.entity == entity && v.var == 0 => Some(u32::from_le_bytes(v.value[..].try_into().unwrap())),
        _ => None,
    };
    sent.iter().filter_map(of).collect()
}

pub fn content() -> crate::sim::Content {
    let mut c = sign_content("BaseSculpture");
    c.truth.pool.insert("SV_RequestFile", REQUEST_FILE);
    c.truth.pool.insert("CL_ReceiveFile", RECEIVE_FILE);
    c
}

pub fn placed(b: &mut Builder) -> (u64, Vec<Packet>) {
    let held = b.hold(SIGN_ITEM);
    place(b, held)
}

pub fn carve(b: &mut Builder, e: u64, cells: &[u8]) -> Vec<Packet> {
    b.h.advance(Duration::from_millis(1100));
    send(b, e, "BaseSculpture.SV_SendSculptureUpdate", sized(&block(ICE, cells, 0)))
}

/// The file a client gets when it asks `e` for `file`.
fn fetched(b: &mut Builder, e: u64, file: u32) -> Option<Vec<u8>> {
    let ask = [&file.to_le_bytes()[..], &[Kind::Sculpt as u8], &RECEIVE_FILE.to_le_bytes()].concat();
    let out = b.h.send(1, super::metabolism_fixture::rpc(e, REQUEST_FILE, ask));
    packets(&out, 1).into_iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == RECEIVE_FILE => {
            let n = u32::from_le_bytes(r.args[4..8].try_into().unwrap()) as usize;
            Some(r.args[8..8 + n].to_vec())
        }
        _ => None,
    })
}

/// Net ids and crcs of the stone blocks vanilla spawned in t1-social-relationships-s2, occl-hunt and clocks5-hunt.
#[test]
fn an_uncarved_stone_has_vanillas_crc() {
    let grid = [30, 36, 30];
    let cells = sculpt::full_block(grid.map(usize::from));
    let seen = [(24955, 0xe5ff_4aef), (24967, 0xc5d4_3ffc), (32120, 0xdd32_5129), (35152, 0xd55d_1fa3), (35252, 0x60db_15c0)];
    for (id, want) in seen {
        assert_eq!(crc(&block(grid, &cells, id), Kind::Sculpt), want, "{id}");
    }
}

#[test]
fn a_carving_is_stored_announced_and_fetched() {
    let mut b = Builder::new(Harness::with_content(at_spawn, content()));
    let (e, sent) = placed(&mut b);
    let fresh = block(ICE, &sculpt::full_block(ICE.map(usize::from)), e);
    assert_eq!(announced(&sent, e), [crc(&fresh, Kind::Sculpt)], "a new one is a whole block");
    assert_eq!(fetched(&mut b, e, crc(&fresh, Kind::Sculpt)), Some(fresh));

    let want = block(ICE, &carved(), e);
    let sent = carve(&mut b, e, &carved());
    assert_eq!(announced(&sent, e), [crc(&want, Kind::Sculpt)]);
    assert_eq!(fetched(&mut b, e, crc(&want, Kind::Sculpt)), Some(want.clone()));

    let sent = carve(&mut b, e, &[0; 100]);
    assert_eq!(announced(&sent, e), [crc(&want, Kind::Sculpt)], "another size leaves the block");

    send(&mut b, e, "BaseSculpture.SV_LockSculpture", vec![]);
    let whole = sculpt::full_block(ICE.map(usize::from));
    assert!(announced(&carve(&mut b, e, &whole), e).is_empty(), "locked");
    send(&mut b, e, "BaseSculpture.SV_UnlockSculpture", vec![]);
    assert_eq!(announced(&carve(&mut b, e, &whole), e).len(), 1);
}

#[test]
fn a_carving_survives_pickup_and_placing() {
    let mut b = Builder::new(Harness::with_content(at_spawn, content()));
    let (e, _) = placed(&mut b);
    carve(&mut b, e, &carved());
    send(&mut b, e, "BaseCombatEntity.RPC_PickupStart", vec![]);
    assert!(b.spawned(SIGN).is_empty(), "picked up");
    let item = sign_items(&b).remove(0);
    let storage = item.instance_data.as_ref().expect("its block's entity").sub_entity.0;
    let old = crc(&block(ICE, &carved(), e), Kind::Sculpt);
    assert_eq!(fetched(&mut b, storage, old), Some(block(ICE, &carved(), e)));

    let player = b.player();
    crate::entity::inventory::update_active_item(b.h.sim.world_mut(), player, item.uid);
    b.h.advance(Duration::from_millis(1100));
    let (again, sent) = place(&mut b, item.held_entity);
    let want = block(ICE, &carved(), again);
    assert_eq!(announced(&sent, again), [old, crc(&want, Kind::Sculpt)], "the kept crc, then its own");
    assert_eq!(fetched(&mut b, again, crc(&want, Kind::Sculpt)), Some(want));
}

fn config(dir: &Path, c: &mut crate::config::ServerConfig) {
    at_spawn(c);
    c.cfg_dir = Some(dir.join("cfg"));
    c.blueprints.db = Some(None);
    c.clans.db = Some(None);
    c.player_states = Some(None);
}

#[test]
fn a_carving_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("rsf-sculpture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    let mut b = Builder::new(Harness::with_content(|c| config(&dir, c), content()));
    let (e, _) = placed(&mut b);
    carve(&mut b, e, &carved());
    let mut b = Builder::new(restart_with(b.h.sim.world(), content(), |c| config(&dir, c)));
    b.h.advance(Duration::from_millis(200));
    let want = block(ICE, &carved(), e);
    assert_eq!(fetched(&mut b, e, crc(&want, Kind::Sculpt)), Some(want));
    let _ = std::fs::remove_dir_all(&dir);
}
