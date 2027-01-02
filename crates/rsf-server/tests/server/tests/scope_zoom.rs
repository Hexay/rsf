//! `ProjectileWeaponMod.SetZoomLevel`: the zoom of a variable scope, set from the gun's holder only.

use std::time::Duration;

use rsf_net::Packet;

use super::damage_fixture::player;
use super::gun_mods::{GUN, SCOPE, content, harness, move_item};
use super::harness::*;
use super::metabolism_fixture::{give, rpc};
use super::persist::restart;
use crate::entity::inventory::{PlayerInventory, update_active_item};
use crate::entity::{NetId, NetIndex};

const SET_ZOOM_LEVEL: u32 = 3_713_130_066;

/// Conn 1 holds a gun with a scope in it; the scope entity's net id.
fn scoped(h: &mut Harness) -> u64 {
    let (gun, _) = give(h, 1, GUN, 1);
    let me = player(h, 1);
    let contents = h.sim.world().get::<PlayerInventory>(me).unwrap().containers.item(gun).unwrap().contents.as_ref().unwrap().uid;
    update_active_item(h.sim.world_mut(), me, gun);
    let (uid, scope) = give(h, 1, SCOPE, 1);
    move_item(h, uid, contents, -1);
    scope
}

/// The zoom and parent `conn` was last sent for the entity.
fn sent(out: &[crate::net::NetCommand], conn: u64, id: u64) -> Option<(i32, bool)> {
    let of = |p| match p {
        Packet::Entities(e) if e.entity.base_networkable.as_ref()?.uid.0 == id => {
            Some((e.entity.projectile_weapon_mod.as_ref()?.zoom_level, e.entity.parent.is_some()))
        }
        _ => None,
    };
    packets(out, conn).into_iter().filter_map(of).next_back()
}

fn zoom(h: &mut Harness, conn: u64, scope: u64, args: Vec<u8>) -> Vec<crate::net::NetCommand> {
    let mut out = h.send(conn, rpc(scope, SET_ZOOM_LEVEL, args));
    out.extend(h.advance(Duration::from_millis(300)));
    out
}

#[test]
fn the_holder_sets_the_zoom_and_everyone_gets_it() {
    let mut h = harness();
    let scope = scoped(&mut h);
    let out = zoom(&mut h, 1, scope, 2i32.to_le_bytes().to_vec());
    assert_eq!(sent(&out, 1, scope), Some((2, true)));
    assert_eq!(sent(&out, 2, scope), Some((2, true)), "another player too");
    let out = zoom(&mut h, 1, scope, 1i32.to_le_bytes().to_vec());
    assert_eq!(sent(&out, 1, scope), Some((1, true)));
}

#[test]
fn another_player_cannot_and_a_short_message_kicks() {
    let mut h = harness();
    let scope = scoped(&mut h);
    let out = zoom(&mut h, 2, scope, 2i32.to_le_bytes().to_vec());
    assert_eq!((sent(&out, 1, scope), sent(&out, 2, scope)), (None, None));
    let out = zoom(&mut h, 1, scope, vec![]);
    assert!(kicked(&out, 1).is_some_and(|why| why.contains("SetZoomLevel")));
}

#[test]
fn the_zoom_survives_a_restart() {
    let mut h = harness();
    let scope = scoped(&mut h);
    zoom(&mut h, 1, scope, 2i32.to_le_bytes().to_vec());
    let h2 = restart(h.sim.world(), content());
    let w = h2.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(scope)];
    let info = crate::entity::save::SaveInfo { for_connection: crate::net::ConnId(1), time: 0.0, frame: 0, real: None, for_disk: true };
    let msg = crate::entity::save::save(w, e, info).unwrap();
    assert_eq!(msg.projectile_weapon_mod.as_deref().map(|m| m.zoom_level), Some(2));
}
