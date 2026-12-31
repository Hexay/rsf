//! A thrown weapon's start spin (`tumbleVelocity`): what `Client_ThrowResult` tells the thrower, what PhysX launches
//! the body with, and which throw takes a recorded spin.

use std::collections::HashMap;

use rsf_physics::v3 as pv3;

use super::building::h;
use super::building_harness::Builder;
use super::explosives::{base, take, throw_rpc};
use crate::rand::{Draws, UnityRandom};
use crate::truth::{Prefabs, StringPool};
use crate::weapons::thrown::DO_THROW;
use crate::weapons::tumble::{DO_THROW_IMPL, throw_tag};

/// The satchel's ThrownWeapon in the fixture.
const HELD: u32 = 2_671_523_489;
/// A state whose next draws are all different.
const S0: [u32; 4] = [123_456_789, 362_436_069, 521_288_629, 88_675_123];

/// A satchel thrown with `tumbleVelocity` `tumble`, `recorded` in place first: `Client_ThrowResult`'s angular velocity.
fn thrown_with(tumble: f32, recorded: impl Fn(&mut Builder, &[u8])) -> (Builder, [f32; 3]) {
    let (mut b, _, _) = base();
    let mut prefabs = b.h.sim.world_mut().resource_mut::<Prefabs>();
    prefabs.get_mut(HELD).unwrap().fields.weapon.thrown.as_mut().unwrap().tumble_velocity = tumble;
    let (mut s, held, at) = take(&mut b, "explosive.satchel", 0.0, 0.0);
    let aim = pv3(-2.0, h(-2.0), 0.0);
    recorded(&mut b, &args(at, aim));
    let out = throw_rpc(&mut b, &mut s, at, held, DO_THROW, aim, Some(0.3));
    let name = b.h.sim.world().resource::<StringPool>().get("Client_ThrowResult");
    let result = out.iter().find_map(|p| match p {
        rsf_net::Packet::RpcMessage(r) if r.name_id == name => Some(r.args.clone()),
        _ => None,
    });
    let result = result.expect("a throw result");
    let part = |i: usize| f32::from_le_bytes(result[result.len() - 12 + i * 4..][..4].try_into().unwrap());
    (b, [part(0), part(1), part(2)])
}

/// `throw_rpc`'s arguments.
fn args(at: crate::math::Vec3, aim: rsf_physics::Vec3) -> Vec<u8> {
    let o = pv3(at.x, at.y + 1.5, at.z);
    let d = (aim - o).normalize_or_zero();
    let floats = [o.x, o.y, o.z, d.x, d.y, d.z, 0.3];
    floats.iter().flat_map(|c| c.to_le_bytes()).chain(77u32.to_le_bytes()).collect()
}

/// One recorded spin of the throw named `tag`, and its draws times 40.
fn record(b: &mut Builder, tag: u64) -> [f32; 3] {
    let mut g = UnityRandom::from_state(S0);
    let spin = std::array::from_fn(|_| g.range(-1.0, 1.0) * 40.0);
    let [a, bb, c, d] = S0;
    let [e, f, gg, hh] = g.s;
    let draws = HashMap::from([(DO_THROW_IMPL.to_owned(), vec![[a, bb, c, d, e, f, gg, hh]])]);
    b.h.sim.world_mut().insert_resource(Draws::tagged(draws, &HashMap::from([(DO_THROW_IMPL.to_owned(), vec![tag])])));
    spin
}

#[test]
fn a_tumbling_weapon_tells_its_thrower_the_spin() {
    let (_, spin) = thrown_with(40.0, |_, _| {});
    assert!(spin.iter().all(|c| *c != 0.0 && c.abs() <= 40.0), "{spin:?}");
    let (_, still) = thrown_with(0.0, |_, _| {});
    assert_eq!(still, [0.0; 3], "a satchel's tumbleVelocity is 0");
}

#[test]
fn a_replayed_throw_takes_its_own_recorded_spin_only() {
    let want = std::cell::Cell::new([0.0; 3]);
    let (b, spin) = thrown_with(40.0, |b, args| want.set(record(b, throw_tag(args))));
    assert_eq!(spin, want.get());
    drop(b);
    let other = std::cell::Cell::new(0);
    let (b, spin) = thrown_with(40.0, |b, args| {
        other.set(throw_tag(args) ^ 1);
        want.set(record(b, other.get()));
    });
    assert_ne!(spin, want.get(), "another throw's");
    assert!(spin.iter().any(|c| *c != 0.0));
    assert!(b.h.sim.world().resource::<Draws>().tag_open(other.get()), "still unused");
}

#[cfg(feature = "physx")]
#[test]
fn physx_launches_the_body_with_the_spin() {
    use crate::item_physics::physx::PhysxBody;
    let on = |b: &mut Builder, _: &[u8]| {
        let w = b.h.sim.world_mut();
        w.resource_mut::<crate::config::ServerConfig>().physx = true;
        let rigidbody = crate::weapons::data::RigidbodyDef { mass: 1.0, drag: 0.0, angular_drag: 0.05, collision: 0, constraints: 0 };
        let mut data = w.resource_mut::<crate::combat::data::CombatData>();
        data.explosives.get_mut(&super::weapons_fixture::SATCHEL_DEPLOYED).unwrap().rigidbody = Some(rigidbody);
    };
    let (mut b, spin) = thrown_with(40.0, on);
    let w = b.h.sim.world_mut();
    let bodies: Vec<PhysxBody> = w.query::<&PhysxBody>().iter(w).copied().collect();
    let [PhysxBody::Pending { w, .. }] = bodies[..] else { panic!("one body to launch: {bodies:?}") };
    assert_eq!(w, spin);
}
