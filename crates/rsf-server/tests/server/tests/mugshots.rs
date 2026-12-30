//! A contact's mugshot: asked for, uploaded, fetched, replaced, refused, kept by a restart, gone with the contact.

use std::path::Path;
use std::time::Duration;

use rsf_deploy::file_storage::{Kind, crc};
use rsf_net::{NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{RelationshipManagerPlayerRelationshipInfo, RelationshipManagerPlayerRelationships};

use super::harness::*;
use super::instant_camera::jpg;
use super::lock_code_secrets::content;
use super::metabolism_fixture::rpc;
use super::persist::restart_with;
use super::saved::{ent, sav_bytes, spawn_group};
use crate::config::ServerConfig;
use crate::entity::player::{PLAYER_PREFAB, Player};
use crate::notify::contacts::RELATIONSHIP_MANAGER_PREFAB;
use crate::sim::Content;
use crate::truth::{PrefabInfo, Prefabs};

pub(super) const A: u64 = 76561198000000011;
pub(super) const B: u64 = 76561198000000012;
const MANAGER: u64 = 6105;
const CONTACTS: u32 = 7_300_001;
const DO_MUGSHOT: u32 = 7_300_002;
const REQUEST_FILE: u32 = 7_300_003;
const RECEIVE_FILE: u32 = 7_300_004;
const RECEIVE_MUGSHOT: u32 = 1_239_936_737;
const CHANGE_RELATIONSHIP: u32 = 1_684_577_101;
const SEND_FRESH_CONTACTS: u32 = 2_178_173_141;
pub(super) const ENEMY: i32 = 3;
pub(super) const FRIEND: i32 = 2;
/// `GetSteamIdHash(A, B)`: the low halves of both ids.
const PART: u32 = 0x4C0B_4C0C;

pub(super) fn world() -> Content {
    let (pos, group) = spawn_group();
    let save = sav_bytes(&[ent(MANAGER, RELATIONSHIP_MANAGER_PREFAB, group, pos)]);
    let mut c = content(&[(MANAGER, RELATIONSHIP_MANAGER_PREFAB, "RelationshipManager")], &save);
    // sight needs the player's bounds
    let v = rsf_physics::v3;
    let bounds = Some(rsf_physics::vanilla::Bounds { center: v(0.0, 0.9, 0.0), extents: v(0.4, 0.9, 0.4) });
    let body = PrefabInfo { id: PLAYER_PREFAB, type_name: "BasePlayer".into(), bounds, ..Default::default() };
    c.truth.prefabs = Prefabs::new([c.truth.prefabs.get(RELATIONSHIP_MANAGER_PREFAB).unwrap().clone(), body]);
    for (name, id) in [
        ("CLIENT_RecieveLocalRelationships", CONTACTS),
        ("CLIENT_DoMugshot", DO_MUGSHOT),
        ("SV_RequestFile", REQUEST_FILE),
        ("CL_ReceiveFile", RECEIVE_FILE),
    ] {
        c.truth.pool.insert(name, id);
    }
    c
}

/// A looks at B from past `seendistance`, so neither becomes an acquaintance by itself.
pub(super) fn joined(mut h: Harness) -> Harness {
    h.join(1, A);
    h.join(2, B);
    let find = |h: &Harness, id| crate::teams::find_player(h.sim.world(), id).unwrap();
    let (a, b) = (find(&h, A), find(&h, B));
    for (conn, e) in [(1, a), (2, b)] {
        let at = h.sim.world().get::<crate::entity::Transform>(e).unwrap().position;
        h.wake(conn, at);
    }
    let w = h.sim.world_mut();
    let mut pos = w.get::<crate::entity::Transform>(a).unwrap().position;
    pos.y += 5.0;
    pos.z += 20.0;
    crate::entity::antihack::teleport(w, b, pos);
    h.advance(Duration::from_secs(12));
    h.sim.world_mut().get_mut::<Player>(a).unwrap().view_angles = crate::math::Vec3::ZERO;
    h
}

pub(super) fn met() -> Harness {
    joined(Harness::with_content(|_| {}, world()))
}

fn call(h: &mut Harness, conn: u64, id: u32, args: Vec<u8>, reply: u32) -> Option<Vec<u8>> {
    // past an RPC's one call per second
    h.advance(Duration::from_millis(2500));
    let out = h.send(conn, rpc(MANAGER, id, args));
    packets(&out, conn).into_iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == reply => Some(r.args),
        _ => None,
    })
}

/// A calls B `kind`; whether A's client is asked for B's picture.
pub(super) fn call_them(h: &mut Harness, kind: i32) -> bool {
    let args = [&B.to_le_bytes()[..], &kind.to_le_bytes()].concat();
    call(h, 1, CHANGE_RELATIONSHIP, args, DO_MUGSHOT).is_some_and(|who| who == B.to_le_bytes())
}

fn upload(h: &mut Harness, data: &[u8]) {
    let size = u32::try_from(data.len()).unwrap();
    let args = [&B.to_le_bytes()[..], &crc(data, Kind::Jpg).to_le_bytes(), &size.to_le_bytes(), data].concat();
    call(h, 1, RECEIVE_MUGSHOT, args, 0);
}

/// A's contact list as sent.
pub(super) fn contacts(h: &mut Harness) -> Vec<RelationshipManagerPlayerRelationshipInfo> {
    let sent = call(h, 1, SEND_FRESH_CONTACTS, Vec::new(), CONTACTS).unwrap();
    NetReader::new(&sent).proto::<RelationshipManagerPlayerRelationships>(Limits::rpc()).unwrap().relations
}

/// The crc A's contact list gives for B.
fn listed(h: &mut Harness) -> Option<u32> {
    contacts(h).iter().find(|r| r.player_id == B).map(|r| r.mugshot_crc)
}

fn fetched(h: &mut Harness, conn: u64, file: u32, part: u32) -> Option<Vec<u8>> {
    let ask = [&file.to_le_bytes()[..], &[Kind::Jpg as u8], &RECEIVE_FILE.to_le_bytes(), &part.to_le_bytes()].concat();
    let got = call(h, conn, REQUEST_FILE, ask, RECEIVE_FILE)?;
    let n = u32::from_le_bytes(got[4..8].try_into().unwrap()) as usize;
    Some(got[8..8 + n].to_vec())
}

#[test]
fn a_mugshot_is_asked_for_stored_and_fetched_by_others() {
    let mut h = met();
    assert!(call_them(&mut h, ENEMY));
    let face = jpg(256);
    upload(&mut h, &face);
    let id = crc(&face, Kind::Jpg);
    assert_eq!(listed(&mut h), Some(id));
    assert_eq!(fetched(&mut h, 1, id, PART), Some(face.clone()));
    assert_eq!(fetched(&mut h, 2, id, PART), Some(face));
}

#[test]
fn a_new_mugshot_replaces_the_old_and_forgetting_deletes_it() {
    let mut h = met();
    assert!(call_them(&mut h, ENEMY));
    upload(&mut h, &jpg(256));
    assert!(call_them(&mut h, FRIEND), "another relationship asks again");
    upload(&mut h, &jpg(200));
    let (old, new) = (crc(&jpg(256), Kind::Jpg), crc(&jpg(200), Kind::Jpg));
    assert_eq!(listed(&mut h), Some(new));
    assert_eq!(fetched(&mut h, 1, old, PART), None);
    assert_eq!(fetched(&mut h, 1, new, PART), Some(jpg(200)));
    call_them(&mut h, 0);
    assert_eq!(listed(&mut h), None);
    assert_eq!(fetched(&mut h, 1, new, PART), None);
}

#[test]
fn only_an_awaited_small_jpg_is_taken_and_a_bad_one_ends_the_wait() {
    let mut h = met();
    upload(&mut h, &jpg(256));
    assert!(matches!(listed(&mut h), None | Some(0)), "not asked for");
    for bad in [jpg(257), b"not a picture".to_vec(), [jpg(256), vec![0; 65_536]].concat()] {
        call_them(&mut h, 0);
        assert!(call_them(&mut h, ENEMY));
        upload(&mut h, &bad);
        assert_eq!(listed(&mut h), Some(0));
        upload(&mut h, &jpg(256));
        assert_eq!(listed(&mut h), Some(0), "the wait is over");
    }
}

fn config(dir: &Path, c: &mut ServerConfig) {
    c.cfg_dir = Some(dir.join("cfg"));
    c.blueprints.db = Some(None);
    c.clans.db = Some(None);
    c.player_states = Some(None);
}

#[test]
fn a_mugshot_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("rsf-mugshot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    let mut h = joined(Harness::with_content(|c| config(&dir, c), world()));
    assert!(call_them(&mut h, ENEMY));
    upload(&mut h, &jpg(256));
    let mut h = restart_with(h.sim.world(), world(), |c| config(&dir, c));
    h.join(1, A);
    let id = crc(&jpg(256), Kind::Jpg);
    assert_eq!(listed(&mut h), Some(id));
    assert_eq!(fetched(&mut h, 1, id, PART + 1), None, "stored under both players' ids");
    assert_eq!(fetched(&mut h, 1, id, PART), Some(jpg(256)));
    let _ = std::fs::remove_dir_all(&dir);
}
