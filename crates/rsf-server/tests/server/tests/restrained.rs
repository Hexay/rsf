//! What a client may do to a cuffed player (`RPC_ReqRemoveCuffs`), sent as an RPC.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::damage_fixture::{Fight, player};
use super::held_tools::{CUFFS, call, holding};
use crate::deployable::ctx::net_id;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player_flags::is_restrained;
use crate::item::container_flags::IS_LOCKED;
use crate::net::NetCommand;

/// A beside B, who wears A's locked cuffs (their item's uid) and holds them.
fn cuffed() -> (Fight, Entity, u64) {
    let (mut f, uid, held) = holding(CUFFS);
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

fn at(f: &mut Fight, target: Entity, key: &str) -> Vec<NetCommand> {
    let id = net_id(f.h.sim.world(), target);
    call(f, id, key, vec![])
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

#[test]
fn a_cuffed_player_cannot_take_their_own_cuffs_off() {
    let (mut f, _, _) = cuffed();
    let a = player(&f.h, 1);
    crate::entity::sash::set_player_flag(f.h.sim.world_mut(), a, crate::entity::player_flags::pf::IS_RESTRAINED, true);
    at(&mut f, a, "BasePlayer.RPC_ReqRemoveCuffs");
    assert!(is_restrained(f.h.sim.world(), a));
}
