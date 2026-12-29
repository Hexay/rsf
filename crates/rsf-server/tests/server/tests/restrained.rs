//! What a client may do to a cuffed player (`RPC_ReqRemoveCuffs`, `RPC_ReqDoRestrainedPush`), sent as RPCs.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{CLIENT_RPCS, CUFFS, FIRST_RPC, call, holding};
use super::metabolism_fixture::health;
use crate::deployable::ctx::net_id;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player_flags::is_restrained;
use crate::item::container_flags::IS_LOCKED;
use crate::net::NetCommand;
use rsf_net::Packet;

/// A beside B, who wears A's locked cuffs (their item's uid) and holds them.
fn cuffed() -> (Fight, Entity, u64) {
    cuffed_in(holding(CUFFS))
}

/// [`cuffed`] in a fight where A holds the cuffs.
pub fn cuffed_in((mut f, uid, held): (Fight, u64, u64)) -> (Fight, Entity, u64) {
    f.h.advance(Duration::from_secs(1));
    let b = player(&f.h, 2);
    crate::entity::sash::set_player_flag(f.h.sim.world_mut(), b, crate::combat::wounded::WOUNDED, true);
    let victim = net_id(f.h.sim.world(), b).to_le_bytes().to_vec();
    call(&mut f, held, "Handcuffs.RPC_ReqLock", victim);
    crate::entity::sash::set_player_flag(f.h.sim.world_mut(), b, crate::combat::wounded::WOUNDED, false);
    f.wait(0.2);
    assert!(is_restrained(f.h.sim.world(), b));
    (f, b, uid)
}

pub fn at(f: &mut Fight, target: Entity, key: &str) -> Vec<NetCommand> {
    let id = net_id(f.h.sim.world(), target);
    call(f, id, key, vec![])
}

fn heard(out: &[NetCommand], conn: u64) -> Vec<(&'static str, Vec<u8>)> {
    let name = |id: u32| CLIENT_RPCS.get(id.checked_sub(FIRST_RPC)? as usize).copied();
    let rpcs = packets(out, conn).into_iter().filter_map(|p| match p {
        Packet::RpcMessage(r) => Some((name(r.name_id)?, r.args)),
        _ => None,
    });
    rpcs.collect()
}

#[test]
fn removed_cuffs_go_to_who_takes_them_off() {
    let (mut f, b, uid) = cuffed();
    let a = player(&f.h, 1);
    at(&mut f, b, "BasePlayer.RPC_ReqRemoveCuffs");
    let w = f.h.sim.world();
    assert!(!is_restrained(w, b));
    let theirs = &w.get::<PlayerInventory>(b).unwrap().containers;
    assert!(theirs.item(uid).is_none());
    assert!(theirs.0.iter().all(|c| c.flags & IS_LOCKED == 0));
    let cuffs = w.get::<PlayerInventory>(a).unwrap().containers.item(uid).expect("with A again");
    assert_eq!(cuffs.flags & crate::item::item_flags::IS_ON, 0);
}

/// `svActiveItemID` outlives the item: the freed player's next tick clears it, and that sends their update
/// (accept-more-v5 on vanilla, 0.12 s after the cuffs came off).
#[test]
fn freed_hands_are_empty_from_the_next_tick_on() {
    let (mut f, b, uid) = cuffed();
    at(&mut f, b, "BasePlayer.RPC_ReqRemoveCuffs");
    let active = |f: &Fight| f.h.sim.world().get::<PlayerInventory>(b).unwrap().active_item;
    assert_eq!(active(&f), uid);
    let tick = super::harness::tick_holding(&mut f.b, f.b_pos, crate::math::Vec3::ZERO, 0, 0);
    let mut out = f.h.send(2, tick);
    out.extend(f.h.advance(Duration::from_millis(200)));
    assert_eq!(active(&f), 0);
    let id = net_id(f.h.sim.world(), b);
    assert!(super::base_harness::last_of(&packets(&out, 1), id).is_some(), "A sees the freed player's update");
}

#[test]
fn a_cuffed_player_cannot_take_their_own_cuffs_off() {
    let (mut f, _, _) = cuffed();
    let a = player(&f.h, 1);
    crate::entity::sash::set_player_flag(f.h.sim.world_mut(), a, crate::entity::player_flags::pf::IS_RESTRAINED, true);
    at(&mut f, a, "BasePlayer.RPC_ReqRemoveCuffs");
    assert!(is_restrained(f.h.sim.world(), a));
}

#[test]
fn a_push_hurts_and_repairs_the_cuffs_at_a_loss() {
    let (mut f, b, uid) = cuffed();
    let mut inv = f.h.sim.world_mut().get_mut::<PlayerInventory>(b).unwrap();
    crate::loot::nested::item_mut(&mut inv.containers, uid).unwrap().condition = Some((50.0, 100.0));
    let before = health(&f.h, b);
    let out = at(&mut f, b, "BasePlayer.RPC_ReqDoRestrainedPush");
    let heard = heard(&out, 2);
    assert_eq!(heard.iter().map(|(n, _)| *n).collect::<Vec<_>>(), ["CL_CancelUnlockMiniGame", "RPC_DoRestrainedPush"]);
    assert_eq!(heard[0].1, 2.0f32.to_le_bytes());
    assert_eq!(heard[1].1[4..8], 3.0f32.to_le_bytes());
    assert_eq!(before - health(&f.h, b), 5.0);
    let w = f.h.sim.world();
    let cuffs = w.get::<PlayerInventory>(b).unwrap().containers.item(uid).unwrap();
    assert_eq!(cuffs.condition, Some((80.0, 80.0)));
}
