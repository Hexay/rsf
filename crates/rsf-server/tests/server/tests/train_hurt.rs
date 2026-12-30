//! What a workcart under way does to a player in front of it and beside it (`TrainCar.VehicleFixedUpdate`'s triggers).

use bevy_ecs::prelude::Entity;

use super::harness::{B_ID, packets};
use super::train_drive::{Driver, aboard, both};
use crate::combat::state::health;
use crate::entity::bounds::world_frame;
use crate::math::Vec3;

/// A second player, awake, and a workcart one notch ahead for 4 s.
fn under_way(physx: bool) -> (Driver, Entity) {
    let mut d = aboard(physx, 30, 5.0, true, 100);
    d.h.join(2, B_ID);
    let p = d.h.sim.world().resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(2)];
    let at = d.at();
    d.h.wake(2, at);
    put(&mut d, p, [0.0, 0.0, 30.0]);
    let w = d.h.sim.world_mut();
    crate::combat::health_port::set_health(w, p, 100.0);
    d.start(1);
    d.hold(0, 64);
    assert!(d.speed() > 2.0, "{} m/s", d.speed());
    (d, p)
}

/// `p` at a point of the car's own space.
fn put(d: &mut Driver, p: Entity, [x, y, z]: [f32; 3]) {
    let (at, rot) = world_frame(d.h.sim.world(), d.car);
    let at = at + rot.rotate(rsf_physics::v3(x, y, z));
    crate::entity::antihack::teleport(d.h.sim.world_mut(), p, Vec3::new(at.x, at.y, at.z));
}

/// The `SetInheritedVelocity`s player 2 got.
fn pushes(d: &Driver, out: &[crate::net::NetCommand]) -> Vec<rsf_physics::Vec3> {
    let id = d.h.sim.world().resource::<crate::truth::StringPool>().get("SetInheritedVelocity");
    let f = |a: &[u8], i: usize| f32::from_le_bytes(a[i..i + 4].try_into().unwrap());
    packets(out, 2)
        .into_iter()
        .filter_map(|p| match p {
            rsf_net::Packet::RpcMessage(r) if r.name_id == id => Some(rsf_physics::v3(f(&r.args, 0), f(&r.args, 4), f(&r.args, 8))),
            _ => None,
        })
        .collect()
}

/// `PlayerHurtFrontTrigger`: 8 times `|trackSpeed|` on the way in (`TrainCar.GetDamageMultiplier`).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_workcart_hurts_who_stands_in_front_of_it_by_its_speed() {
    both(|physx| {
        let (mut d, p) = under_way(physx);
        put(&mut d, p, [0.0, 0.2, 6.5]);
        let speed = d.speed();
        while health(d.h.sim.world(), p) > 99.0 {
            d.hold(0, 1);
            assert!(d.speed() < speed * 1.5, "never hurt");
        }
        let lost = 100.0 - health(d.h.sim.world(), p);
        println!("physx {physx}: {lost} lost at {speed} to {} m/s", d.speed());
        assert!(lost >= 8.0 * speed - 1.0 && lost <= 8.0 * d.speed() + 1.0, "{lost} at {speed}");
    });
}

/// `PlayerRepelTrigger`: 5 m/s away from the middle each step, 75 a second from the second second on, a zero at the end.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_workcart_under_way_pushes_who_stands_beside_it() {
    both(|physx| {
        let (mut d, p) = under_way(physx);
        let mut got = Vec::new();
        for _ in 0..14 {
            put(&mut d, p, [1.3, 0.0, 0.1]);
            let out = d.tick(0);
            got.extend(pushes(&d, &out));
        }
        let (_, rot) = world_frame(d.h.sim.world(), d.car);
        let right = rot.rotate(rsf_physics::v3(1.0, 0.0, 0.0));
        println!("physx {physx}: {} pushes, first {:?}, health {}", got.len(), got.first(), health(d.h.sim.world(), p));
        assert!(got.len() >= 11, "{} pushes", got.len());
        for v in &got {
            assert!((v.length() - 5.0).abs() < 1e-3 && v.dot(right) > 4.0 && v.y > 0.0, "{v:?}");
        }
        assert!(health(d.h.sim.world(), p) > 99.0, "DamageDelay");
        for _ in 0..12 {
            put(&mut d, p, [1.3, 0.0, 0.1]);
            d.tick(0);
        }
        let left = health(d.h.sim.world(), p);
        assert!((left - 25.0).abs() < 1.0, "health {left}");
        put(&mut d, p, [20.0, 0.0, 0.0]);
        let mut last = Vec::new();
        for _ in 0..4 {
            let out = d.tick(0);
            last.extend(pushes(&d, &out));
        }
        assert!(last.iter().all(|v| v.length() == 0.0), "{last:?}");
    });
}

/// `TriggerPlayerForce.OnDisable`: a trigger that goes off lets go of who is in it, with a zero.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_workcart_coming_to_a_stop_lets_go_of_who_stands_beside_it() {
    let (mut d, p) = under_way(false);
    d.tap(rsf_vehicle::input::button::BACKWARD, 1);
    while d.speed() > 1.5 {
        d.hold(0, 1);
    }
    let mut got = Vec::new();
    for _ in 0..24 {
        put(&mut d, p, [1.3, 0.0, 0.1]);
        let out = d.tick(0);
        got.extend(pushes(&d, &out));
    }
    assert!(d.speed() < 1.0);
    assert!(got.len() >= 3, "{got:?}");
    let zeros = got.iter().filter(|v| v.length() == 0.0).count();
    assert_eq!((zeros, got.last().unwrap().length()), (1, 0.0), "{got:?}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_standing_workcart_neither_hurts_nor_pushes() {
    let mut d = aboard(false, 30, 5.0, true, 0);
    d.h.join(2, B_ID);
    let p = d.h.sim.world().resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(2)];
    let at = d.at();
    d.h.wake(2, at);
    let before = health(d.h.sim.world(), p);
    put(&mut d, p, [1.3, 0.0, 0.1]);
    for _ in 0..32 {
        let out = d.tick(0);
        assert!(pushes(&d, &out).is_empty());
    }
    assert_eq!(health(d.h.sim.world(), p), before);
}
