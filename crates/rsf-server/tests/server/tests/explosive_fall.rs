//! A C4 stuck to a wall falls when the wall dies (`OnParentRemoved` → `UnStick`): its position
//! ticks carry `Client_BodyVelocity` for the thrower, gravity from rest, then six more after it
//! stops; a recorded fall (`rsf.pins` `bodies`) takes over at its first contact.

use rsf_net::Packet;
use rsf_physics::v3 as pv3;

use super::building::h;
use super::building_harness::Builder;
use super::explosives::{base, entity, explosives, take, throw_rpc, wait};
use crate::weapons::body_pins::{BodyPin, TrackStep};

type Tick = ([f32; 3], [f32; 3], [f32; 3]);

/// Per position tick of `id` that carried a body velocity: (position, velocity, angular).
fn ticks(b: &Builder, out: &[Packet], id: u64) -> Vec<Tick> {
    let name = b.h.sim.world().resource::<crate::truth::StringPool>().get("Client_BodyVelocity");
    let mut pos = None;
    let mut found = Vec::new();
    for p in out {
        match p {
            Packet::EntityPosition(e) if e.id == id => pos = Some([e.position.x, e.position.y, e.position.z]),
            Packet::RpcMessage(r) if r.entity == id && r.name_id == name => {
                let f: Vec<f32> = r.args.chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
                found.push((pos.take().expect("a position tick first"), [f[0], f[1], f[2]], [f[3], f[4], f[5]]));
            }
            _ => {}
        }
    }
    found
}

/// A C4 placed on the stone wall, then the wall killed (with `pin` recorded for its prefab, its
/// `at` counted from the kill): the C4's ticks over the next 2 s.
fn knock_loose(pin: Option<BodyPin>) -> Vec<Tick> {
    let (mut b, _, wall) = base();
    let (mut s, held, at) = take(&mut b, "explosive.timed", 1.8, 0.0);
    throw_rpc(&mut b, &mut s, at, held, crate::weapons::thrown::DO_DROP, pv3(2.5, h(4.0) + 1.0, 0.0), None);
    let (c4, parent) = explosives(&mut b)[0];
    assert_eq!(parent, entity(&b, wall), "stuck to the wall");
    let id = b.h.sim.world().get::<crate::entity::Networkable>(c4).unwrap().id.0;
    if let Some(mut p) = pin {
        let w = b.h.sim.world_mut();
        p.at += crate::weapons::body_pins::clock(w).expect("in game");
        p.prefab = w.get::<crate::entity::Networkable>(c4).unwrap().prefab_id;
        let mut pins = crate::gather::pins::SpawnPins::default();
        pins.bodies.push(p);
        w.insert_resource(pins);
    }
    let e = entity(&b, wall).unwrap();
    crate::entity::kill::kill(b.h.sim.world_mut(), e);
    let out = wait(&mut b, &mut s, at, 2);
    ticks(&b, &out, id)
}

/// `DoStick` on a model bone of the wall (throws-v1's storage box), which the fixture's wall doesn't have.
const WALL_BONE: u32 = 0x7100_00b0;

/// A C4 that breaks the wall and `item` beside it, both on the wall's bone: the second outlives the wall, falls and
/// goes off at its own time, on the twig foundation beside it.
fn second_charge_outlives_the_wall(item: &str) {
    let (mut b, foundation, wall) = base();
    let wall_e = entity(&b, wall).unwrap();
    crate::combat::hurt::set_health(b.h.sim.world_mut(), wall_e, 200.0);
    let mut charges = Vec::new();
    for (item, z) in [("explosive.timed", 0.0), (item, 0.6)] {
        let (mut s, held, at) = take(&mut b, item, 1.8, z);
        throw_rpc(&mut b, &mut s, at, held, crate::weapons::thrown::DO_DROP, pv3(2.5, h(4.0) + 1.0, z), None);
        let (e, parent) = explosives(&mut b).into_iter().find(|x| charges.iter().all(|(c, _, _)| *c != x.0)).unwrap();
        assert_eq!(parent, Some(wall_e), "{item} sticks to the wall");
        crate::children::parenting::set_parent(b.h.sim.world_mut(), e, Some(wall_e), WALL_BONE, true, false);
        charges.push((e, s, at));
    }
    let (second, mut s, at) = charges.pop().unwrap();
    let w = b.h.sim.world_mut();
    let now = crate::determinism::start::time(w);
    let mut x = w.get_mut::<crate::weapons::explosive::Explosive>(second).unwrap();
    (x.explode_at, x.dud_chance) = (Some(now + 9.5), 0.0);
    let y = |b: &Builder| b.h.sim.world().get::<crate::entity::Transform>(second).unwrap().position.y;
    let stuck_at = y(&b);
    wait(&mut b, &mut s, at, 9);
    assert!(entity(&b, wall).is_none(), "the first charge breaks the wall");
    assert_eq!(explosives(&mut b), vec![(second, None)], "the second lost its parent and is still there");
    assert!(y(&b) < stuck_at - 0.3, "it fell: {} from {stuck_at}", y(&b));
    assert!(entity(&b, foundation).is_some());
    wait(&mut b, &mut s, at, 1);
    assert!(explosives(&mut b).is_empty(), "it went off at its own time");
    assert!(entity(&b, foundation).is_none(), "with its damage");
}

#[test]
fn a_c4_on_a_wall_another_c4_breaks_falls_and_explodes() {
    second_charge_outlives_the_wall("explosive.timed");
}

#[test]
fn a_satchel_on_a_wall_a_c4_breaks_falls_and_explodes() {
    second_charge_outlives_the_wall("explosive.satchel");
}

const G: f32 = -9.81 * 0.0625;

fn falling(t: &[Tick]) -> usize {
    t.iter().take_while(|x| x.1 != [0.0; 3]).count()
}

#[test]
fn a_c4_whose_wall_dies_falls_from_rest_and_ticks_six_more_times_at_rest() {
    let t = knock_loose(None);
    let n = falling(&t);
    assert!(n >= 3, "{t:?}");
    for (i, x) in t[..n].iter().enumerate() {
        assert!((x.1[1] - G * (i + 1) as f32).abs() < 1e-4, "step {i}: {:?}", x.1);
        assert_eq!([x.1[0], x.1[2]], [0.0, 0.0]);
    }
    assert_eq!(t.len() - n, 7, "the rest tick and NetworkPositionTick's six after it: {t:?}");
}

#[test]
fn a_recorded_fall_takes_over_at_the_first_contact() {
    let t = knock_loose(None);
    let n = falling(&t);
    let from = t[n - 1].0;
    let step = |dx: f32, dy: f32, vel: [f32; 3], ang: [f32; 3]| TrackStep {
        pos: [from[0] + dx, from[1] + dy, from[2]],
        rot: [0.0, 90.0, 0.0],
        vel,
        ang,
    };
    let pin = BodyPin {
        prefab: 0,
        at: 0.0625 * n as f64,
        from,
        track: vec![step(0.1, -0.2, [1.5, -0.7, -1.0], [-2.0, 0.1, -3.4]), step(0.2, -0.25, [0.0; 3], [0.0; 3])],
    };
    let t = knock_loose(Some(pin));
    assert_eq!(falling(&t[..n]), n, "its own free fall first: {t:?}");
    assert_eq!((t[n].1, t[n].2), ([1.5, -0.7, -1.0], [-2.0, 0.1, -3.4]), "the recorded bounce: {t:?}");
    let rest = t[n + 1].0;
    assert!((rest[0] - (from[0] + 0.2)).abs() < 1e-3 && (rest[1] - (from[1] - 0.25)).abs() < 1e-3, "{rest:?}");
    assert_eq!(t.len(), n + 2 + 6, "then six ticks at rest");
}
