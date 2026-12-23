//! What a restart must not take from a player: a buried stash stays buried and can be dug up, a locked car
//! stays locked and still takes its code.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_net::{Packet, Payload, RpcMessage};

use super::harness::{Harness, packets, tick};
use super::restart_hooks::{CAR, STASH, restarted};
use crate::base::flags::{RESERVED5, RESERVED10};
use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::save::should_network_to;
use crate::entity::visibility::LIMBO_GROUP;
use crate::entity::Networkable;
use crate::math::Vec3;
use crate::vehicle::engine::Engine;
use crate::vehicle::modular_car::lock;

fn group(w: &World, e: Entity) -> Option<u32> {
    w.get::<Networkable>(e).unwrap().group
}

fn player(h: &mut Harness) -> Entity {
    let w = h.sim.world_mut();
    let mut q = w.query::<(Entity, &Player)>();
    q.iter(w).find(|(_, p)| p.owner.is_some()).unwrap().0
}

#[test]
fn a_buried_stash_stays_buried_and_can_be_dug_up() {
    let (mut h, stash) = restarted(STASH, |w, e| ctx::set(w, e, RESERVED5, true));
    assert_eq!(group(h.sim.world(), stash), Some(LIMBO_GROUP), "RemoveFromNetworkRange");
    h.join(1, 7);
    let at = Vec3::new(5.0, 1.0, 4.0);
    let p = player(&mut h);
    let start = crate::entity::bounds::position(h.sim.world(), p).unwrap();
    let (mut s, _) = h.wake(1, Vec3::new(start.x, start.y, start.z));
    crate::entity::antihack::teleport(h.sim.world_mut(), p, at);
    assert!(!should_network_to(h.sim.world_mut(), stash, p), "a joined client is not sent it");
    let mut look = |h: &mut Harness, aim: Vec3| {
        for _ in 0..30 {
            h.send(1, tick(&mut s, at, aim));
            h.advance(Duration::from_millis(100));
        }
    };
    look(&mut h, Vec3::new(-40.0, 0.0, 0.0));
    assert!(ctx::has(h.sim.world(), stash, RESERVED5), "looking away digs nothing");
    look(&mut h, Vec3::new(56.0, 0.0, 0.0));
    let w = h.sim.world();
    let seen = (
        crate::entity::bounds::position(w, p),
        crate::entity::bounds::position(w, stash),
        crate::entity::bounds::eyes_position(w, p),
        crate::combat::player::body_forward(w, p),
        crate::entity::trigger_frame::prefab_trigger(w, stash, "TriggerStashPlayer"),
        ctx::is_invoking(w, p, crate::deployable::Timer::Display(crate::deployable::display::Timer::CheckStashReveal)),
    );
    assert!(!ctx::has(w, stash, RESERVED5), "two seconds' look uncovers it: {seen:?}");
    assert_ne!(group(h.sim.world(), stash), Some(LIMBO_GROUP));
    assert!(should_network_to(h.sim.world_mut(), stash, p));
}

/// `limitNetworking` tells a viewer twice: OnNetworkLimitStart, then the switch to Limbo.
#[test]
fn a_client_within_3_m_buries_a_stash() {
    let (mut h, stash) = restarted(STASH, |_, _| {});
    h.join(1, 7);
    let p = player(&mut h);
    let start = crate::entity::bounds::position(h.sim.world(), p).unwrap();
    h.wake(1, Vec3::new(start.x, start.y, start.z));
    h.advance(Duration::from_secs(4));
    let id = h.sim.world().get::<Networkable>(stash).unwrap().id.0;
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == "StashContainer.RPC_HideStash")).unwrap().0;
    let hide = |h: &mut Harness, at: Vec3| {
        crate::entity::antihack::teleport(h.sim.world_mut(), p, at);
        let mut out = h.send(1, RpcMessage { entity: id, name_id, args: vec![] }.encode().unwrap());
        for _ in 0..35 {
            out.extend(h.advance(Duration::from_millis(100)));
        }
        packets(&out, 1).iter().filter(|m| matches!(m, Packet::EntityDestroy(d) if d.id == id)).count()
    };
    assert_eq!(hide(&mut h, Vec3::new(5.0, 1.0, 9.0)), 0, "IsVisible(3)");
    assert!(!ctx::has(h.sim.world(), stash, RESERVED5));
    let (destroys, refusals) = super::guns_fixture::validate_logs(|| hide(&mut h, Vec3::new(5.0, 1.0, 4.0)));
    assert_eq!(destroys, 2, "{refusals:?} flags {:x}", ctx::flags(h.sim.world(), stash));
    assert!(ctx::has(h.sim.world(), stash, RESERVED5));
    assert_eq!(group(h.sim.world(), stash), Some(LIMBO_GROUP));
}

#[test]
fn a_locked_car_keeps_its_lock_and_takes_its_code() {
    let (mut h, car) = restarted(CAR, |w, e| {
        assert!(!lock::try_add_a_lock(w, e, "12a4", 42), "four digits only");
        assert!(lock::try_add_a_lock(w, e, "1234", 42));
        ctx::set(w, e, RESERVED10, true);
    });
    assert!(lock::has_a_lock(h.sim.world(), car));
    assert!(!ctx::has(h.sim.world(), car, RESERVED10), "a lockout ends with a restart");
    h.join(1, 7);
    let (_, _) = h.wake(1, Vec3::new(5.0, 1.0, 4.0));
    let p = player(&mut h);
    let w = h.sim.world_mut();
    if w.get::<Engine>(car).is_none() {
        w.entity_mut(car).insert(Engine(rsf_vehicle::Vehicle::default()));
    }
    assert!(!lock::player_can_use(w, car, p, false), "a stranger's storage access");
    assert!(!lock::try_open_with_code(w, car, p, "0000"));
    assert_eq!(w.get::<Engine>(car).unwrap().0.car.wrong_codes, 1);
    assert!(lock::try_open_with_code(w, car, p, "1234"));
    assert!(lock::player_can_use(w, car, p, false), "whitelisted");
    lock::remove_lock(w, car);
    assert!(!lock::try_open_with_code(w, car, p, "1234"), "no lock: every code is refused");
    assert!(lock::player_can_use(w, car, p, false));
}

#[test]
fn eight_wrong_codes_block_entry() {
    let (mut h, car) = restarted(CAR, |w, e| assert!(lock::try_add_a_lock(w, e, "1234", 42)));
    h.join(1, 7);
    let p = player(&mut h);
    let w = h.sim.world_mut();
    if w.get::<Engine>(car).is_none() {
        w.entity_mut(car).insert(Engine(rsf_vehicle::Vehicle::default()));
    }
    for n in 0..8 {
        assert!(!ctx::has(w, car, RESERVED10), "blocked after {n}");
        assert!(!lock::try_open_with_code(w, car, p, "0000"));
    }
    assert!(ctx::has(w, car, RESERVED10) && !lock::try_open_with_code(w, car, p, "1234"));
    lock::clear_code_entry_blocked(w, car);
    assert!(!ctx::has(w, car, RESERVED10));
    assert_eq!(w.get::<Engine>(car).unwrap().0.car.wrong_codes, 0);
}
