//! BallistaGun ammo and reload on the harness: ReloadProgress's 0.1 s steps to a loaded round,
//! what stops a reload (cancel, dismount, distance), the Cannon's ammo gate and progress reset,
//! the Mortar's sight of its muzzle, SwitchAmmoTo's give-back, the admin reload commands.

use rsf_net::{ConsoleCommandC2S, Packet, Payload, RpcMessage};
use serde_json::{Value, json};

use super::ballista_fixture::*;
use super::damage_fixture::player;
use super::harness::packets;
use crate::base::flags::{self, RESERVED4, RESERVED5};
use crate::entity::{Networkable, Transform};
use crate::guns::ammo::{amount_of, find_items_by_itemid, give_to_inventory};
use crate::math::Vec3;
use crate::net::{ConnId, NetCommand};
use crate::truth::StringPool;
use crate::vehicle::ballista::{pose, reload};

const RELOAD_START: u32 = 2_817_383_917;
const CANCEL_RELOAD: u32 = 1_188_838_966;
const SWITCH_AMMO: u32 = 4_118_009_042;
const START_RELOADING: u32 = 0x7200_0002;
const HAMMERHEAD: i32 = 1_000_001;

/// The static ballista as `kind` (`None`, "Cannon", "Mortar"), its bolt an `ItemModProjectile`
/// ammo, a second bolt type, `ammoPrefabs` = [pitchfork, hammerhead]; `fields` patched last.
fn gun(kind: Option<&str>, fields: impl FnOnce(&mut Value)) -> Bal {
    let mut b = Bal::with_fixture(
        |d| {
            d["items"][0]["components"] = json!([{"$type": "ItemModProjectile", "ammoType": "BALLISTA_ARROW"}]);
            let mut other = d["items"][0].clone();
            other["itemid"] = json!(HAMMERHEAD);
            other["shortname"] = json!("ballista.bolt.hammerhead");
            d["items"].as_array_mut().unwrap().push(other);
            let e = &mut d["entities"][0];
            e["fields"]["ammoPrefabs"] =
                json!([{"item": "item:ballista.bolt.pitchfork"}, {"item": "item:ballista.bolt.hammerhead"}]);
            let chain = e["typeChain"].as_array_mut().unwrap();
            match kind {
                Some("Mortar") => chain.splice(0..0, [json!("Mortar"), json!("Cannon")]).for_each(drop),
                Some(k) => chain.insert(0, json!(k)),
                None => {}
            }
            fields(&mut e["fields"]);
        },
        true,
    );
    let mut pool = b.h.sim.world_mut().resource_mut::<StringPool>();
    for (n, id) in [
        ("CLIENT_StartReloading", START_RELOADING),
        ("SERVER_ReloadStart", RELOAD_START),
        ("SERVER_CancelReload", CANCEL_RELOAD),
        ("SERVER_SwitchAmmoTo", SWITCH_AMMO),
    ] {
        pool.insert(n, id);
    }
    b
}

fn rpc(b: &mut Bal, name_id: u32, args: Vec<u8>) -> Vec<NetCommand> {
    let msg = RpcMessage { entity: b.gun_id, name_id, args };
    b.h.send(1, msg.encode().unwrap())
}

fn give(b: &mut Bal, itemid: i32, n: i32) {
    let p = player(&b.h, 1);
    give_to_inventory(b.h.sim.world_mut(), p, itemid, n);
}

fn count(b: &Bal, itemid: i32) -> i32 {
    let (w, p) = (b.h.sim.world(), player(&b.h, 1));
    find_items_by_itemid(w, p, itemid).iter().map(|&u| amount_of(w, p, u)).sum()
}

fn has(b: &Bal, flag: i32) -> bool {
    flags::has(b.h.sim.world(), b.gun, flag)
}

fn rpcs(out: &[NetCommand], gun: u64, name_id: u32) -> Vec<Vec<u8>> {
    let f = |p| match p {
        Packet::RpcMessage(r) if r.name_id == name_id && r.entity == gun => Some(r.args),
        _ => None,
    };
    packets(out, 1).into_iter().filter_map(f).collect()
}

fn snapshots(out: &[NetCommand], gun: u64) -> usize {
    let of_gun = |p: &Packet| matches!(p, Packet::Entities(e) if super::building::id_of(&e.entity) == gun);
    packets(out, 1).iter().filter(|p| of_gun(p)).count()
}

/// A mounted rider with `bolts` pitchfork bolts who has sent `SERVER_ReloadStart`.
fn reloading(kind: Option<&str>, bolts: i32) -> (Bal, Vec<NetCommand>) {
    let mut b = gun(kind, |_| {});
    if bolts > 0 {
        give(&mut b, PITCHFORK, bolts);
    }
    b.mount();
    let out = rpc(&mut b, RELOAD_START, vec![]);
    (b, out)
}

#[test]
fn a_reload_steps_to_a_loaded_round() {
    let (mut b, out) = reloading(None, 2);
    let rider = b.h.sim.world().get::<Networkable>(player(&b.h, 1)).unwrap().id.0;
    assert_eq!(rpcs(&out, b.gun_id, START_RELOADING), vec![rider.to_le_bytes().to_vec()]);
    assert!(has(&b, RESERVED4));
    let mid = b.run(100);
    assert!(snapshots(&mid, b.gun_id) >= 9, "an immediate update per step");
    let g = b.state();
    assert!(g.reload_progress > 0.3 && g.reload_progress < 0.5, "{}", g.reload_progress);
    assert_eq!((g.magazine.contents, count(&b, PITCHFORK)), (0, 2));
    b.run(180);
    let g = b.state();
    assert_eq!((g.reload_progress, g.magazine.contents, g.reloader), (1.0, 1, None));
    assert!(!has(&b, RESERVED4) && has(&b, RESERVED5));
    assert!(reload::is_loaded(b.h.sim.world(), b.gun));
    assert_eq!(count(&b, PITCHFORK), 1);
    let synced = b.run(40);
    assert!(rpcs(&synced, b.gun_id, RECEIVE_AIM_DIR).iter().any(|a| a.last() == Some(&1)), "forced aim sync");
}

#[test]
fn a_ballista_cancel_keeps_its_progress() {
    let (mut b, _) = reloading(None, 1);
    b.run(40);
    let before = b.state().reload_progress;
    rpc(&mut b, CANCEL_RELOAD, vec![]);
    assert!(!has(&b, RESERVED4));
    assert_eq!((b.state().reload_progress, b.state().reloader), (before, None));
    b.run(40);
    assert_eq!(b.state().reload_progress, before);
}

#[test]
fn a_cannon_cancel_drops_its_progress_and_sends_it() {
    let (mut b, _) = reloading(Some("Cannon"), 1);
    b.run(40);
    assert!(b.state().reload_progress > 0.0);
    let out = rpc(&mut b, CANCEL_RELOAD, vec![]);
    assert_eq!(b.state().reload_progress, 0.0);
    assert!(!has(&b, RESERVED4));
    assert!(snapshots(&out, b.gun_id) >= 1);
}

#[test]
fn dismounting_stops_the_reload() {
    let (mut b, _) = reloading(Some("Cannon"), 1);
    b.run(20);
    let p = player(&b.h, 1);
    crate::vehicle::dismount::dismount_player(b.h.sim.world_mut(), p, b.gun, None);
    assert!(!has(&b, RESERVED4));
    assert_eq!((b.state().reload_progress, b.state().reloader), (0.0, None));
}

#[test]
fn a_reloader_3m_away_stops_it() {
    let (mut b, _) = reloading(None, 1);
    let p = player(&b.h, 1);
    let w = b.h.sim.world_mut();
    let g = w.get::<crate::vehicle::ballista::Gun>(b.gun).unwrap().clone();
    let at = pose::position(w, b.gun, &g, 0);
    w.get_mut::<Transform>(p).unwrap().position = Vec3::new(at.x + 3.01, at.y, at.z);
    reload::reload_progress(w, b.gun);
    assert!(!has(&b, RESERVED4));
    assert_eq!(b.state().reloader, None);
}

#[test]
fn a_cannon_without_ammo_refuses_then_lowers_its_aim() {
    let mut b = gun(Some("Cannon"), |f| f["reloadAimDirHeight"] = json!(-0.1));
    b.mount();
    let out = rpc(&mut b, RELOAD_START, vec![]);
    assert!(rpcs(&out, b.gun_id, START_RELOADING).is_empty());
    assert!(!has(&b, RESERVED4));
    give(&mut b, PITCHFORK, 1);
    b.run(30);
    let out = rpc(&mut b, RELOAD_START, vec![]);
    assert!(has(&b, RESERVED4));
    assert_eq!(b.state().aim_dir.y, -0.1);
    assert!(rpcs(&out, b.gun_id, RECEIVE_AIM_DIR).iter().any(|a| a.last() == Some(&1)));
}

#[test]
fn a_mortar_needs_sight_of_its_muzzle() {
    let (b, _) = reloading(Some("Mortar"), 1);
    assert!(has(&b, RESERVED4));
    let mut b = gun(Some("Mortar"), |_| {});
    give(&mut b, PITCHFORK, 1);
    b.mount();
    let w = b.h.sim.world_mut();
    let g = w.get::<crate::vehicle::ballista::Gun>(b.gun).unwrap().clone();
    let m = pose::position(w, b.gun, &g, g.def.nodes.muzzle.unwrap());
    let floor = b.at.y + ANCHOR_Y;
    w.insert_resource(ground(b.at, floor, &[([m.x, m.y, m.z], [0.4, 0.4, 0.4])]));
    let out = rpc(&mut b, RELOAD_START, vec![]);
    assert!(rpcs(&out, b.gun_id, START_RELOADING).is_empty());
    assert!(!has(&b, RESERVED4));
}

#[test]
fn switching_ammo_gives_the_loaded_round_back() {
    let (mut b, _) = reloading(None, 1);
    b.run(280);
    assert_eq!((b.state().magazine.contents, count(&b, PITCHFORK)), (1, 0));
    rpc(&mut b, SWITCH_AMMO, PITCHFORK.to_le_bytes().to_vec());
    assert_eq!(b.state().magazine.contents, 1, "the same type: nothing");
    let out = rpc(&mut b, SWITCH_AMMO, HAMMERHEAD.to_le_bytes().to_vec());
    let m = b.state().magazine;
    assert_eq!((m.contents, m.ammo_type, count(&b, PITCHFORK)), (0, HAMMERHEAD, 1));
    assert!(!has(&b, RESERVED5));
    assert!(snapshots(&out, b.gun_id) >= 1);
}

#[test]
fn ballistagun_reload_loads_every_gun_in_reach() {
    let mut b = gun(None, |_| {});
    crate::conn::connection_mut(b.h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
    let out = b.h.send(1, ConsoleCommandC2S("ballistagun.reload 7".into()).encode().unwrap());
    let replies: Vec<String> =
        packets(&out, 1).into_iter().filter_map(|p| if let Packet::ConsoleMessage(m) = p { Some(m.0) } else { None }).collect();
    assert_eq!(replies, vec!["Reloaded 1 ballistas.".to_owned()]);
    let g = b.state();
    assert_eq!((g.reload_progress, g.magazine.contents, g.magazine.ammo_type), (1.0, 1, HAMMERHEAD));
    assert!(has(&b, RESERVED5) && reload::is_loaded(b.h.sim.world(), b.gun));
    assert_eq!(b.h.sim.console("ballistagun.reload").as_deref(), Some("Null player."));
    assert_eq!(b.h.sim.console("cannon.adminfire").as_deref(), Some("Player is null"));
}
