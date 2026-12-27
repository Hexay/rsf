//! Code locks on a door: deploying into the lock slot, setting the code (which locks), the
//! whitelist, a guest code, wrong-code shocks and the entry lockout, taking the lock back.

use super::base_fixture::*;
use super::base_harness::*;
use super::building::id_of;
use super::building_harness::{Builder, commands, snapshot};
use super::privilege::entity;
use crate::base::code_lock::{RPC_CHANGE_CODE, TRY_LOCK, TRY_UNLOCK, UNLOCK_WITH_CODE};
use crate::base::door::RPC_OPEN_DOOR;
use crate::base::flags::{LOCKED, OPEN, RESERVED11};
use crate::base::lock::RPC_TAKE_LOCK;
use crate::combat::state::health;

const DENIED: &str = "assets/prefabs/locks/keypad/effects/lock.code.denied.prefab";
const UNLOCKED: &str = "assets/prefabs/locks/keypad/effects/lock.code.unlock.prefab";
const SHOCK: &str = "assets/prefabs/locks/keypad/effects/lock.code.shock.prefab";
const UPDATED: &str = "assets/prefabs/locks/keypad/effects/lock.code.updated.prefab";

/// DoDeploy of the held `item` (a lock) onto entity `target`: the lock's snapshot.
pub fn deploy_lock(b: &mut Builder, item: &str, prefab: u32, target: u64) -> rsf_proto::generated::protobuf::Entity {
    deploy_lock_packets(b, item, prefab, target).0
}

/// [`deploy_lock`] and what the player got.
pub fn deploy_lock_packets(
    b: &mut Builder,
    item: &str,
    prefab: u32,
    target: u64,
) -> (rsf_proto::generated::protobuf::Entity, Vec<rsf_net::Packet>) {
    let (_, held) = hold_item(b, item);
    let ps = rpc(b, held, crate::base::deployer::DO_DEPLOY, deploy_args(target));
    let s = snapshot(&ps, prefab).unwrap_or_else(|| panic!("no {item}: {:?}", commands(&ps)));
    (s, ps)
}

pub fn deploy_args(target: u64) -> Vec<u8> {
    let ray = [0.0f32, 0.0, 0.0, 0.0, 0.0, 1.0];
    ray.iter().flat_map(|f| f.to_le_bytes()).chain(target.to_le_bytes()).collect()
}

pub fn code_args(code: &str, guest: bool) -> Vec<u8> {
    let mut a = string_arg(code);
    a.push(u8::from(guest));
    a
}

/// A locked code lock "1234" on a door, player 2 (userid 8) at the door too.
fn locked_door() -> (Builder, u64, u64, bevy_ecs::prelude::Entity) {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, out);
    let l = id_of(&deploy_lock(&mut b, "lock.code", CODE_LOCK, id));
    rpc(&mut b, l, RPC_CHANGE_CODE, code_args("1234", false));
    let p2 = second_player(&mut b, out);
    (b, id, l, p2)
}

#[test]
fn a_deployed_locks_world_pose_is_its_doors() {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, out);
    let l = id_of(&deploy_lock(&mut b, "lock.code", CODE_LOCK, id));
    let (d, l) = (entity(&b, id).unwrap(), entity(&b, l).unwrap());
    let w = b.h.sim.world();
    let at = |e| crate::entity::bounds::world_frame(w, e).0;
    assert_ne!(at(d), rsf_physics::Vec3::ZERO);
    assert_eq!(at(l), at(d));
}

#[test]
fn a_code_lock_goes_into_the_doors_lock_slot() {
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, out) = door(&mut b, &f);
    let id = id_of(&d);
    stand(&mut b, 1, out);
    let (lock, ps) = deploy_lock_packets(&mut b, "lock.code", CODE_LOCK, id);
    let l = id_of(&lock);
    let deploy_fx = "assets/prefabs/locks/keypad/effects/lock-code-deploy.prefab";
    assert_eq!(effects(&ps, &b), vec![deploy_fx.to_string()]);
    let parent = lock.parent.as_deref().unwrap();
    let bone = b.h.sim.world().resource::<crate::truth::StringPool>().get("lock");
    assert_eq!((parent.uid.0, parent.bone), (id, bone));
    let be = lock.base_entity.as_deref().unwrap();
    assert_eq!((be.pos.x, be.pos.y, be.pos.z, be.flags), (0.0, 0.0, 0.0, 0));
    let cl = lock.code_lock.as_deref().unwrap();
    assert!(!cl.has_code && !cl.has_auth);
    let slots = last_of(&ps, id).and_then(|s| s.entity_slots).expect("door update with its slot");
    assert_eq!(slots.slot_lock.0, l);
    assert_eq!(b.amount(1_159_991_980), 0, "lock.code used");

    let ps = rpc(&mut b, l, RPC_CHANGE_CODE, code_args("12a4", false));
    assert!(effects(&ps, &b).is_empty(), "not numeric");
    let ps = rpc(&mut b, l, RPC_CHANGE_CODE, code_args("1234", false));
    assert_eq!(effects(&ps, &b), vec![UPDATED.to_string()]);
    let s = last_of(&ps, l).unwrap();
    assert_ne!(flags_of(&s) & LOCKED, 0, "the first code locks");
    let cl = s.code_lock.as_deref().unwrap();
    assert!(cl.has_code && cl.has_auth && !cl.has_guest_code);
    // Dying with the door: the lock goes too.
    let de = entity(&b, id).unwrap();
    crate::entity::kill::kill(b.h.sim.world_mut(), de);
    assert!(entity(&b, l).is_none());
}

#[test]
fn only_listed_players_open_a_locked_door() {
    let (mut b, id, l, _) = locked_door();
    let ps = rpc_from(&mut b, 2, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(effects(&ps, &b), vec![DENIED.to_string()]);
    assert_eq!(world_flags(&b, id) & OPEN, 0);
    let ps = rpc(&mut b, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(effects(&ps, &b), vec![UNLOCKED.to_string()]);
    assert_eq!(world_flags(&b, id) & OPEN, OPEN);
    advance(&mut b, 1500);
    rpc(&mut b, id, crate::base::door::RPC_CLOSE_DOOR, Vec::new());
    advance(&mut b, 1000);
    // The right code whitelists player 2.
    let ps = rpc_from(&mut b, 2, l, UNLOCK_WITH_CODE, string_arg("1234"));
    assert_eq!(effects(&ps, &b), vec![UPDATED.to_string()]);
    rpc_from(&mut b, 2, id, RPC_OPEN_DOOR, Vec::new());
    assert_eq!(world_flags(&b, id) & OPEN, OPEN);
}

#[test]
fn a_guest_code_admits_guests_and_wrong_codes_shock_then_block() {
    let (mut b, _, l, p2) = locked_door();
    // A guest code needs the lock unlocked.
    rpc(&mut b, l, RPC_CHANGE_CODE, code_args("5555", true));
    assert!(!b.h.sim.world().get::<crate::base::lock::LockState>(entity(&b, l).unwrap()).is_some_and(|s| matches!(&s.kind, crate::base::lock::Kind::Code(c) if c.has_guest_code)));
    rpc(&mut b, l, TRY_UNLOCK, Vec::new());
    assert_eq!(world_flags(&b, l) & LOCKED, 0);
    rpc(&mut b, l, RPC_CHANGE_CODE, code_args("5555", true));
    rpc(&mut b, l, TRY_LOCK, Vec::new());
    assert_eq!(world_flags(&b, l) & LOCKED, LOCKED);
    let ps = rpc_from(&mut b, 2, l, UNLOCK_WITH_CODE, string_arg("5555"));
    assert_eq!(effects(&ps, &b), vec![UPDATED.to_string()]);
    let lock = last_of(&ps, l).unwrap();
    let cl = lock.code_lock.as_deref().unwrap();
    assert!(cl.has_guest_code && cl.has_guest_auth && !cl.has_auth, "player 2's view");

    // A third account has nothing: the shocks grow by 5 per wrong code.
    let le = entity(&b, l).unwrap();
    let w = b.h.sim.world_mut();
    if let Some(mut s) = w.get_mut::<crate::base::lock::LockState>(le)
        && let crate::base::lock::Kind::Code(c) = &mut s.kind
    {
        c.guests.clear();
    }
    let mut hurt = Vec::new();
    for _ in 0..8 {
        crate::combat::state::set_any_health(b.h.sim.world_mut(), p2, 100.0);
        let ps = rpc_from(&mut b, 2, l, UNLOCK_WITH_CODE, string_arg("0000"));
        assert_eq!(effects(&ps, &b), vec![DENIED.to_string(), SHOCK.to_string()]);
        hurt.push(100.0 - health(b.h.sim.world(), p2));
        let warned = commands(&ps).iter().any(|c| c.contains("codelock.blockwarning"));
        assert_eq!(warned, hurt.len() > 5, "warned past 5 wrong codes");
    }
    assert_eq!(hurt, [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0]);
    assert_eq!(world_flags(&b, l) & RESERVED11, RESERVED11, "entry blocked at 8");
    let ps = rpc_from(&mut b, 2, l, UNLOCK_WITH_CODE, string_arg("1234"));
    assert!(effects(&ps, &b).is_empty(), "blocked: no code is read");
    advance(&mut b, 900_000);
    assert_eq!(world_flags(&b, l) & RESERVED11, 0, "lockoutcooldown 900 s");
}

#[test]
fn an_unlocked_lock_is_taken_back() {
    let (mut b, id, l, _) = locked_door();
    rpc(&mut b, l, RPC_TAKE_LOCK, Vec::new());
    assert!(entity(&b, l).is_some(), "locked: CanRemove needs it unlocked");
    rpc(&mut b, l, TRY_UNLOCK, Vec::new());
    let ps = rpc(&mut b, l, RPC_TAKE_LOCK, Vec::new());
    assert!(entity(&b, l).is_none());
    assert_eq!(b.amount(1_159_991_980), 1, "{:?}", commands(&ps));
    let s = last_of(&advance(&mut b, 200), id);
    assert!(s.is_none_or(|s| s.entity_slots.is_none()), "slot cleared");
}
