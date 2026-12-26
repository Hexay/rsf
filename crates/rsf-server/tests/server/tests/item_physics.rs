//! Dropped items fall onto the synthetic map's terrain and go to sleep (`item_physics`), and a
//! player's `ItemCmd` drop throws the item along its view.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::gather::{Player, player};
use super::harness::*;
use crate::entity::Transform;
use crate::entity::world_item::{WorldItem, drop, drop_moving};
use crate::gather::give::create;
use crate::item_physics::ItemBody;
use crate::math::Vec3;
use crate::world::WorldInfo;

pub(super) const SCRAP: i32 = -932_201_673;
/// The resting pivot above the ground: the burlap sack's sphere (radius less offset) plus the
/// contact skin.
fn rest() -> f32 {
    let lib = crate::testing::synthetic_world_models();
    let (radius, offset) = crate::item_physics::world_model::sphere_of(&lib, 764_921_758).unwrap();
    radius - offset + crate::item_physics::integrate::SKIN
}

fn at(p: &Player, e: Entity) -> Vec3 {
    p.h.sim.world().get::<Transform>(e).unwrap().position
}

fn ground(p: &Player, v: Vec3) -> f32 {
    p.h.sim.world().resource::<WorldInfo>().height.height(v.x, v.z)
}

fn wait(p: &mut Player, secs: f32) {
    for _ in 0..(secs / 0.05).round() as u32 {
        p.h.advance(Duration::from_millis(50));
    }
}

#[test]
fn a_dropped_item_falls_to_the_terrain_and_sleeps() {
    let mut p = player();
    let start = Vec3::new(p.pos.x, ground(&p, p.pos) + 3.0, p.pos.z);
    let w = p.h.sim.world_mut();
    let item = create(w, SCRAP, 3).unwrap();
    let e = drop(w, item, start).unwrap();
    wait(&mut p, 0.5);
    // Semi-implicit Euler at 50 Hz, as PhysX steps: ½ g t (t + dt), less a little drag.
    let fallen = start.y - at(&p, e).y;
    let (t, dt) = (0.5f32, crate::item_physics::FIXED_DT);
    let euler = 0.5 * 9.81 * t * (t + dt);
    assert!((fallen - euler).abs() < 0.05, "{fallen} vs {euler}");
    wait(&mut p, 2.0);
    let rest = at(&p, e);
    assert!((rest.y - (ground(&p, rest) + self::rest())).abs() < 0.02, "{rest:?}");
    let w = p.h.sim.world();
    assert!(w.get::<ItemBody>(e).is_none(), "asleep: no longer simulated");
}

#[test]
fn a_thrown_item_lands_ahead_and_comes_to_rest() {
    let mut p = player();
    let start = Vec3::new(p.pos.x, ground(&p, p.pos) + 1.5, p.pos.z);
    let w = p.h.sim.world_mut();
    let item = create(w, SCRAP, 1).unwrap();
    let e = drop_moving(w, item, start, rsf_physics::v3(0.0, 0.0, 4.0)).unwrap();
    wait(&mut p, 3.0);
    let rest = at(&p, e);
    // ~0.55 s of flight at 4 m/s, then friction (0.6 × the landing's normal speed) stops it.
    let ahead = rest.z - start.z;
    assert!((1.8..3.5).contains(&ahead), "{ahead}");
    assert!((rest.x - start.x).abs() < 0.05);
    assert!(p.h.sim.world().get::<ItemBody>(e).is_none());
}

#[test]
fn a_falling_item_sends_its_position_every_tick_until_six_after_it_rests() {
    let mut p = player();
    let start = Vec3::new(p.pos.x, ground(&p, p.pos) + 3.0, p.pos.z);
    let w = p.h.sim.world_mut();
    let item = create(w, SCRAP, 1).unwrap();
    let e = drop(w, item, start).unwrap();
    let id = w.get::<crate::entity::Networkable>(e).unwrap().id.0;
    let t0 = w.resource::<crate::sim::SimTime>().seconds();
    let mut sent = Vec::new();
    for _ in 0..400 {
        let out = p.h.advance(Duration::from_millis(5));
        let now = p.h.sim.world().resource::<crate::sim::SimTime>().seconds() - t0;
        for pk in packets(&out, 1) {
            if let rsf_net::Packet::EntityPosition(m) = pk
                && m.id == id
            {
                sent.push((now, m.time, Vec3::from_proto(&m.position)));
            }
        }
    }
    // InvokeRandomized(NetworkPositionTick, 0.1, 0.095, ±0.005): the mean period.
    assert!((sent[0].0 - 0.1).abs() < 0.006, "{sent:?}");
    for w in sent.windows(2) {
        assert!((w[1].0 - w[0].0 - 0.095).abs() < 0.006, "{sent:?}");
    }
    for (_, fixed, _) in &sent {
        let steps = fixed / crate::item_physics::FIXED_DT;
        assert!((steps - steps.round()).abs() < 1e-3, "Time.fixedTime {fixed}");
    }
    let rest = at(&p, e);
    let still = sent.iter().rev().take_while(|s| s.2 == rest).count();
    assert!(still >= 6, "{sent:?}");
    assert!(p.h.sim.world().get::<ItemBody>(e).is_none(), "asleep");
    for _ in 0..20 {
        let out = p.h.advance(Duration::from_millis(50));
        let more = packets(&out, 1).into_iter().any(|pk| matches!(pk, rsf_net::Packet::EntityPosition(m) if m.id == id));
        assert!(!more, "silent once stopped: {sent:?}");
    }
}

pub(super) fn drop_cmd(uid: u64) -> Vec<u8> {
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(4u32.to_le_bytes());
    args.extend(b"drop");
    args.extend(1i32.to_le_bytes());
    args.extend(0f32.to_le_bytes());
    rsf_net::Payload::encode(&rsf_net::RpcMessage {
        entity: A_ID,
        name_id: crate::entity::rpc_inventory::ITEM_CMD,
        args,
    })
    .unwrap()
}

#[test]
fn a_player_drop_is_thrown_four_metres_a_second_along_the_body() {
    let mut p = player();
    let uid = A_ID + 4;
    p.h.send(1, drop_cmd(uid));
    let w = p.h.sim.world_mut();
    let e = w
        .query::<(Entity, &WorldItem)>()
        .iter(w)
        .find(|(_, i)| i.0.uid == uid)
        .map(|(e, _)| e)
        .unwrap();
    let body = *w.get::<ItemBody>(e).unwrap();
    // No tick turned or moved the player: BodyForward is still the spawn point's facing.
    let thrower = w.query::<(Entity, &crate::entity::player::Player)>().iter(w).map(|(e, _)| e).next().unwrap();
    let f = crate::combat::player::body_forward(w, thrower);
    assert!((body.velocity.x - 4.0 * f.x).abs() < 1e-5 && (body.velocity.z - 4.0 * f.z).abs() < 1e-5, "{body:?} {f:?}");
    wait(&mut p, 3.0);
    let rest = at(&p, e);
    let along = (rest.x - p.pos.x) * f.x + (rest.z - p.pos.z) * f.z;
    assert!(along > 1.0, "{rest:?} from {:?} along {f:?}", p.pos);
}
