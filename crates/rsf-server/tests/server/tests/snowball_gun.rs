//! `SnowballGun` from its client: one snowball fills the magazine with the gun's own ammo.

use rsf_net::Packet;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{ProjectileShoot, ProjectileShootProjectile};
use serde_json::{Value, json};

use super::guns_fixture::{Gunner, gun_files, gunner_with, v3};
use super::harness::*;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER};
use crate::entity::{NetId, NetIndex};
use crate::gather::give::{create, place};
use crate::guns::magazine::Magazine;
use crate::guns::{CL_PROJECT, RELOAD, START_RELOAD};
use crate::item::moves::{BELT, MAIN};
use crate::sim::Content;

pub(super) const GUN: i32 = 1_103_488_722;
pub(super) const SNOWBALL: i32 = -363_689_972;
pub(super) const AMMO: i32 = 550_753_330;
const GUN_ENTITY: &str = "assets/prefabs/misc/xmas/snowballgun/snowballgun.entity.prefab";

/// entities.json's and items.json's snowball gun, added to `files`.
pub(super) fn add_gun(files: &mut [String]) {
    let mut ents: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let magazine = json!({"allowAmmoSwitching": true, "allowPlayerReloading": true, "ammoType": "item:snowball", "capacity": 50, "contents": 0,
        "definition": {"ammoTypes": "SNOWBALL", "builtInSize": 50}});
    ents.push(json!({"prefabID": 3_228_215_527_u32, "path": GUN_ENTITY, "type": "SnowballGun",
        "typeChain": ["SnowballGun", "BaseProjectile", "AttackEntity", "HeldEntity", "BaseEntity"],
        "fields": {"handBone": "r_prop", "deployDelay": 1.0, "repeatDelay": 0.15, "reloadTime": 1.0, "canUnloadAmmo": false,
            "OverrideProjectile": "item:ammo.snowballgun", "primaryMagazine": magazine}}));
    files[1] = Value::Array(ents).to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    let mut add = |itemid: i32, name: &str, stack: i32, component: Value| {
        items.push(json!({"itemid": itemid, "shortname": name, "stackable": stack, "flags": "0", "itemType": "Generic", "category": "Weapon",
            "condition": {"enabled": false, "max": 0.0}, "components": [component],
            "projectile": {"$name": name, "damageTypes": [{"amount": 8.0, "type": "Blunt"}], "thickness": 0.3}}));
    };
    let ammo = json!({"$type": "ItemModProjectile", "ammoType": "SNOWBALL", "category": "bullet", "numProjectiles": 1,
        "projectileObject": "assets/prefabs/ammo/rifle/riflebullet.prefab", "projectileVelocity": 50.0});
    add(GUN, "snowballgun", 1, json!({"$type": "ItemModEntity", "entityPrefab": GUN_ENTITY}));
    add(SNOWBALL, "snowball", 1, ammo.clone());
    add(AMMO, "ammo.snowballgun", 128, ammo);
    files[3] = Value::Array(items).to_string();
}

/// The gun drawn, `loaded` rounds in it, `snowballs` in the main inventory.
fn armed(snowballs: usize, loaded: i32) -> Gunner {
    let mut files = gun_files();
    add_gun(&mut files);
    let mut g = gunner_with(Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() });
    let w = g.h.sim.world_mut();
    let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
    for (itemid, to) in std::iter::once((GUN, BELT)).chain(std::iter::repeat_n((SNOWBALL, MAIN), snowballs)) {
        let it = create(w, itemid, 1).unwrap();
        if itemid == GUN {
            (g.item, g.gun) = (it.uid, it.held_entity);
        }
        place(w, p, it, |c, defs, i| c.give(defs, i, Some(to))).unwrap();
    }
    g.wait(1.2);
    if loaded > 0 {
        let w = g.h.sim.world_mut();
        let e = w.resource::<NetIndex>().0[&NetId(g.gun)];
        let mut m = w.get_mut::<Magazine>(e).unwrap();
        (m.contents, m.ammo_type) = (loaded, AMMO);
    }
    g
}

/// `StartReload`, the gun's 1 s, `Reload`; whether the inventory went out with the reload.
fn reload(g: &mut Gunner) -> bool {
    g.rpc(g.gun, START_RELOAD, Vec::new());
    g.wait(1.0);
    let out = g.rpc(g.gun, RELOAD, Vec::new());
    packets(&out, 1).iter().any(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER))
}

fn loaded(g: &Gunner) -> (i32, i32) {
    let m = g.magazine();
    (m.contents, m.ammo_type)
}

#[test]
fn one_snowball_fills_the_gun_with_its_own_ammo() {
    let mut g = armed(3, 0);
    assert_eq!(loaded(&g), (0, SNOWBALL));
    assert!(reload(&mut g), "ServerUpdate(0) in the reload");
    assert_eq!(loaded(&g), (50, AMMO));
    assert_eq!(g.amount(SNOWBALL), 2);
}

/// `CanRefundAmmo`: neither `StartReload` nor the reload gives the rounds left back.
#[test]
fn what_is_left_in_the_gun_is_lost_on_a_reload() {
    let mut g = armed(1, 20);
    g.rpc(g.gun, START_RELOAD, Vec::new());
    assert_eq!(loaded(&g), (20, AMMO), "no switch back to snowballs");
    g.wait(1.0);
    g.rpc(g.gun, RELOAD, Vec::new());
    assert_eq!(loaded(&g), (50, AMMO));
    assert_eq!((g.amount(SNOWBALL), g.amount(AMMO)), (0, 0));
}

#[test]
fn without_a_snowball_the_gun_stays_as_it_is() {
    let mut g = armed(0, 20);
    reload(&mut g);
    assert_eq!(loaded(&g), (20, AMMO));
}

/// `BaseProjectile.SwitchAmmoTo` runs `ItemManager.DoRemoves`: what was used up before leaves the inventory it sends.
#[test]
fn an_ammo_switch_takes_used_up_items_out() {
    let mut g = armed(1, 0);
    let gun = g.gun;
    let w = g.h.sim.world_mut();
    let (p, gun) = (w.resource::<NetIndex>().0[&NetId(A_ID)], w.resource::<NetIndex>().0[&NetId(gun)]);
    let uid = w.get::<PlayerInventory>(p).unwrap().containers.0[MAIN].items[0].uid;
    crate::item::removes::remove_player_item(w, p, uid);
    crate::guns::load::switch_ammo_to(w, p, gun, AMMO);
    assert!(w.get::<PlayerInventory>(p).unwrap().containers.0[MAIN].items.is_empty());
    assert_eq!(loaded(&g), (0, AMMO));
}

#[test]
fn the_reloaded_gun_fires() {
    let mut g = armed(1, 0);
    reload(&mut g);
    g.wait(0.5);
    let shot = |ammo_type: i32, id: i32, at| ProjectileShoot {
        ammo_type,
        projectiles: vec![ProjectileShootProjectile { projectile_id: id, start_pos: at, start_vel: v3(50.0, 0.0, 0.0), seed: 7 }],
    };
    let eyes = g.eyes();
    g.rpc(g.gun, CL_PROJECT, shot(SNOWBALL, 1, eyes.clone()).to_bytes().unwrap());
    assert_eq!(loaded(&g).0, 50, "a thrown snowball isn't its ammo");
    g.rpc(g.gun, CL_PROJECT, shot(AMMO, 2, eyes).to_bytes().unwrap());
    assert_eq!(loaded(&g).0, 49);
}
