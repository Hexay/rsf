//! Explosives on the building fixture (26139947 protection.json values): C4 placed on a stone
//! wall (550 Explosion × BlockStone 0.5 = 275 a charge, two to break it), a thrown satchel
//! sticking to the wall (75 Explosion, 200 Blunt, 200 Stab → 51.5 on stone), a dud satchel picked
//! back up, C4 on a twig foundation collapsing its wall, and a rocket's impact on the wall.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_physics::{Vec3, v3 as pv3};

use super::building::{aim_socket, builder, foundation, h, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::{packets, tick_holding};
use super::weapons_fixture::{ROCKET_AMMO, SATCHEL};
use crate::building::Block;
use crate::combat::hurt::{Combat, set_health};
use crate::entity::{NetId, NetIndex};
use crate::truth::Protections;
use crate::truth::fields::damage_type;
use crate::truth::protection::Protection;
use crate::weapons::explosive::Explosive;
use crate::weapons::world_object::Parented;

/// 26139947's BlockTwig/BlockStone amounts that explosives touch; grades 0 and 2 use them.
fn protections(b: &mut Builder) {
    let w = b.h.sim.world_mut();
    let table = |pairs: &[(&str, f32)]| {
        let mut p = [0.0; crate::truth::fields::DAMAGE_TYPES];
        for (t, a) in pairs {
            p[damage_type(t).unwrap()] = *a;
        }
        Protection(p)
    };
    let twig = table(&[("Blunt", 0.8), ("Stab", 0.8), ("Explosion", 0.0)]);
    let stone = table(&[("Blunt", 0.98), ("Stab", 0.95), ("Explosion", 0.5)]);
    w.resource_mut::<Protections>().insert("BlockTwig", twig);
    w.resource_mut::<Protections>().insert("BlockStone", stone);
    let mut defs = w.resource_mut::<crate::building::defs::BuildingDefs>();
    for g in defs.grades.iter_mut() {
        match g.grade {
            0 => g.damage_protection = Some("BlockTwig".into()),
            2 => g.damage_protection = Some("BlockStone".into()),
            _ => {}
        }
    }
}

pub(super) fn entity(b: &Builder, id: u64) -> Option<Entity> {
    b.h.sim.world().resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn health(b: &Builder, id: u64) -> f32 {
    b.h.sim.world().get::<Combat>(entity(b, id).unwrap()).unwrap().health
}

/// A twig foundation 4 m east and a wall on its west edge (x = 2.5); the wall made stone (500).
pub(super) fn base() -> (Builder, u64, u64) {
    let mut b = builder(0.0, 0.0, &[]);
    protections(&mut b);
    super::weapons_fixture::insert_bodies(b.h.sim.world_mut());
    b.give_main("wood", 100);
    let f = foundation(&mut b);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(&b, WALL, id_of(&f), "foundation/sockets/wall-female/1", fp, fq, pv3(0.0, 0.0, -1.5));
    let wall = id_of(&snapshot(&b.place(held, &m), WALL).expect("a wall"));
    let e = entity(&b, wall).unwrap();
    let w = b.h.sim.world_mut();
    w.get_mut::<Block>(e).unwrap().grade = 2;
    set_health(w, e, 500.0);
    (b, id_of(&f), wall)
}

/// `itemid` in the belt and held from `(x, h(x), z)` past its deploy delay; the item's held id.
pub(super) fn take(b: &mut Builder, shortname: &str, x: f32, z: f32) -> (rsf_net::TickStream, u64, crate::math::Vec3) {
    let (uid, held) = b.give(shortname, 1, crate::item::moves::BELT);
    let p = b.player();
    let at = crate::math::Vec3::new(x, h(x), z);
    crate::entity::antihack::teleport(b.h.sim.world_mut(), p, at);
    crate::entity::inventory::update_active_item(b.h.sim.world_mut(), p, uid);
    let mut s = rsf_net::TickStream::default();
    b.h.send(1, tick_holding(&mut s, at, crate::math::Vec3::ZERO, 0, uid));
    b.h.advance(Duration::from_millis(3200));
    (s, held, at)
}

fn eye(at: crate::math::Vec3) -> Vec3 {
    pv3(at.x, at.y + 1.5, at.z)
}

/// `name(eye, dir[, scale], id)` from the held thrown weapon.
pub(super) fn throw_rpc(b: &mut Builder, s: &mut rsf_net::TickStream, at: crate::math::Vec3, held: u64, name: u32, aim: Vec3, scale: Option<f32>) -> Vec<rsf_net::Packet> {
    let o = eye(at);
    let d = (aim - o).normalize_or_zero();
    let mut args = Vec::new();
    for c in [o.x, o.y, o.z, d.x, d.y, d.z] {
        args.extend(c.to_le_bytes());
    }
    if let Some(s) = scale {
        args.extend(s.to_le_bytes());
    }
    args.extend(77u32.to_le_bytes());
    let uid = b.h.sim.world().get::<crate::entity::inventory::PlayerInventory>(b.player()).unwrap().active_item;
    let msg = rsf_net::RpcMessage { entity: held, name_id: name, args };
    let mut out = b.h.send(1, tick_holding(s, at, crate::math::Vec3::ZERO, 0, uid));
    out.extend(b.h.send(1, rsf_net::Payload::encode(&msg).unwrap()));
    packets(&out, 1)
}

/// Every explosive alive, with its parent.
pub(super) fn explosives(b: &mut Builder) ->Vec<(Entity, Option<Entity>)> {
    let w = b.h.sim.world_mut();
    let found: Vec<Entity> = w.query::<(Entity, &Explosive)>().iter(w).map(|(e, _)| e).collect();
    found.into_iter().map(|e| (e, w.get::<Parented>(e).map(|p| p.parent))).collect()
}

/// Ticks for `secs` (the player keeps holding what it holds).
pub(super) fn wait(b: &mut Builder, s: &mut rsf_net::TickStream, at: crate::math::Vec3, secs: u32) -> Vec<rsf_net::Packet> {
    let mut out = Vec::new();
    for _ in 0..secs {
        let uid = b.h.sim.world().get::<crate::entity::inventory::PlayerInventory>(b.player()).map_or(0, |i| i.active_item);
        out.extend(b.h.send(1, tick_holding(s, at, crate::math::Vec3::ZERO, 0, uid)));
        out.extend(b.h.advance(Duration::from_secs(1)));
    }
    packets(&out, 1)
}

const DO_THROW: u32 = crate::weapons::thrown::DO_THROW;
const DO_DROP: u32 = crate::weapons::thrown::DO_DROP;

#[test]
fn c4_placed_on_a_stone_wall_takes_275_a_charge_and_two_break_it() {
    let (mut b, _, wall) = base();
    let wall_e = entity(&b, wall).unwrap();
    for n in 0..2 {
        let (mut s, held, at) = take(&mut b, "explosive.timed", 1.8, 0.0);
        let ps = throw_rpc(&mut b, &mut s, at, held, DO_DROP, pv3(2.5, h(4.0) + 1.0, 0.0), None);
        let throw_result = ps.iter().any(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == 0x7100_0002));
        assert!(throw_result, "Client_ThrowResult for the predicted drop");
        let stuck = explosives(&mut b);
        assert_eq!(stuck.len(), 1, "C4 {n}");
        assert_eq!(stuck[0].1, Some(wall_e), "C4 {n} is stuck to the wall");
        wait(&mut b, &mut s, at, 11);
        assert!(explosives(&mut b).is_empty(), "the 10 s fuse ran out");
        if n == 0 {
            assert_eq!(health(&b, wall), 225.0, "500 − 550 × (1 − 0.5)");
        }
    }
    b.h.advance(Duration::from_millis(500));
    assert!(entity(&b, wall).is_none(), "the second charge breaks it");
}

#[test]
fn a_thrown_satchel_sticks_to_the_wall_and_deals_its_stone_damage() {
    let (mut b, _, wall) = base();
    let wall_e = entity(&b, wall).unwrap();
    let (mut s, held, at) = take(&mut b, "explosive.satchel", 1.8, 0.0);
    let mut out = throw_rpc(&mut b, &mut s, at, held, DO_THROW, pv3(2.5, h(4.0) + 1.0, 0.0), Some(1.0));
    out.extend(wait(&mut b, &mut s, at, 1));
    let stuck = explosives(&mut b);
    assert_eq!(stuck.len(), 1);
    assert_eq!(stuck[0].1, Some(wall_e), "it flew onto the wall and stuck");
    let body_velocity = b.h.sim.world().resource::<crate::truth::StringPool>().get("Client_BodyVelocity");
    let zero = [0u8; 24];
    let velocities: Vec<&[u8]> = out
        .iter()
        .filter_map(|p| match p {
            rsf_net::Packet::RpcMessage(r) if r.name_id == body_velocity => Some(r.args.as_slice()),
            _ => None,
        })
        .collect();
    assert!(!velocities.contains(&zero.as_slice()), "none once stuck: its Rigidbody is gone");
    // ForceExplode's dud chance: none.
    b.h.sim.world_mut().get_mut::<Explosive>(stuck[0].0).unwrap().dud_chance = 0.0;
    wait(&mut b, &mut s, at, 37);
    assert!(explosives(&mut b).is_empty());
    // 75 × 0.5 + 200 × (1 − 0.98) + 200 × (1 − 0.95).
    assert_eq!(health(&b, wall), 448.5);
}

#[test]
fn a_dud_satchel_fizzles_and_is_picked_back_up() {
    let (mut b, _, _) = base();
    let (mut s, held, at) = take(&mut b, "explosive.satchel", 0.0, 0.0);
    // Thrown at the ground 2 m ahead: nothing to stick to.
    throw_rpc(&mut b, &mut s, at, held, DO_THROW, pv3(-2.0, h(-2.0), 0.0), Some(0.3));
    wait(&mut b, &mut s, at, 2);
    let found = explosives(&mut b);
    assert_eq!(found.len(), 1);
    let (e, parent) = found[0];
    assert!(parent.is_none());
    let id = b.h.sim.world().get::<crate::entity::Networkable>(e).unwrap().id.0;
    let on = |b: &Builder| crate::weapons::explosive::has_flag(b.h.sim.world(), e, crate::weapons::world_object::flags::ON);
    assert!(on(&b), "the wick burns");
    b.h.sim.world_mut().get_mut::<Explosive>(e).unwrap().dud_chance = 1.0;
    let pickup = crate::weapons::explosive::dud::RPC_PICKUP;
    let msg = rsf_net::RpcMessage { entity: id, name_id: pickup, args: Vec::new() };
    let near = crate::math::Vec3::new(-1.5, h(-1.5), 0.0);
    let p = b.player();
    crate::entity::antihack::teleport(b.h.sim.world_mut(), p, near);
    wait(&mut b, &mut s, near, 1);
    b.h.send(1, rsf_net::Payload::encode(&msg).unwrap());
    assert!(entity(&b, id).is_some(), "a burning wick cannot be picked up");
    wait(&mut b, &mut s, near, 37);
    assert!(entity(&b, id).is_some() && !on(&b), "a dud: the wick went out, it stays");
    b.h.send(1, rsf_net::Payload::encode(&msg).unwrap());
    assert!(entity(&b, id).is_none());
    assert_eq!(b.amount(SATCHEL), 1, "the satchel is back");
}

#[test]
fn a_satchel_at_the_throwers_feet_kills_outright_through_its_player_damage() {
    let (mut b, _, _) = base();
    let (mut s, held, at) = take(&mut b, "explosive.satchel", 0.0, 0.0);
    throw_rpc(&mut b, &mut s, at, held, DO_DROP, pv3(0.5, h(0.5), 0.0), None);
    wait(&mut b, &mut s, at, 1);
    let (e, parent) = explosives(&mut b)[0];
    assert!(parent.is_none(), "terrain has no entity to stick to");
    b.h.sim.world_mut().get_mut::<Explosive>(e).unwrap().dud_chance = 0.0;
    wait(&mut b, &mut s, at, 37);
    let w = b.h.sim.world();
    let p = w.get::<crate::entity::player::Player>(b.player()).unwrap();
    // 400 Explosion × (1 − d / 4) at under a metre; Explosion is no cause for wounding.
    assert_eq!(p.lifestate, crate::entity::player::life::DEAD);
    assert!(!p.has(crate::combat::wounded::WOUNDED));
}

#[test]
fn c4_on_a_twig_foundation_breaks_it_and_its_wall_collapses() {
    let (mut b, f, wall) = base();
    // Standing on the foundation (its top 5.2 m, above the sloped terrain west of x = 4), placed
    // straight down: DoDrop reaches 1.5 m.
    let (mut s, held, at) = take(&mut b, "explosive.timed", 3.0, 0.5);
    throw_rpc(&mut b, &mut s, at, held, DO_DROP, pv3(3.0, h(3.0) - 1.0, 0.5), None);
    let on = explosives(&mut b)[0].1;
    assert_eq!(on, entity(&b, f), "on the foundation");
    wait(&mut b, &mut s, at, 12);
    assert!(entity(&b, f).is_none(), "550 Explosion through BlockTwig's 0");
    assert!(entity(&b, wall).is_none(), "the unsupported wall collapsed");
    let phys = b.h.sim.world().resource::<crate::physics::Physics>();
    let mut hits = Vec::new();
    phys.world.overlap_sphere(pv3(4.0, h(4.0), 0.0), 3.0, &rsf_physics::QueryFilter::mask(-1), &mut hits);
    let owners: Vec<u64> = hits.into_iter().filter_map(|c| phys.world.describe(c).map(|(_, o)| o)).collect();
    assert!(!owners.contains(&f) && !owners.contains(&wall), "no colliders outlive them: {owners:?}");
}

#[test]
fn a_rocket_flies_into_the_wall_and_its_blast_hurts_it() {
    let (mut b, _, wall) = base();
    let (mut s, held, at) = take(&mut b, "rocket.launcher", -2.0, 0.0);
    {
        let w = b.h.sim.world_mut();
        let e = w.resource::<NetIndex>().0[&NetId(held)];
        let mut m = w.get_mut::<crate::guns::magazine::Magazine>(e).unwrap();
        (m.contents, m.ammo_type) = (1, ROCKET_AMMO);
    }
    let o = eye(at);
    let mut args = Vec::new();
    for c in [o.x, o.y, o.z, 1.0, 0.0, 0.0] {
        args.extend(c.to_le_bytes());
    }
    args.push(0);
    let msg = rsf_net::RpcMessage { entity: held, name_id: crate::weapons::launcher::SV_LAUNCH, args };
    let uid = b.h.sim.world().get::<crate::entity::inventory::PlayerInventory>(b.player()).unwrap().active_item;
    b.h.send(1, tick_holding(&mut s, at, crate::math::Vec3::ZERO, 0, uid));
    let (_, logs) = super::guns_fixture::validate_logs(|| b.h.send(1, rsf_net::Payload::encode(&msg).unwrap()));
    assert_eq!(explosives(&mut b).len(), 1, "the rocket is out: {logs:?}");
    wait(&mut b, &mut s, at, 2);
    assert!(explosives(&mut b).is_empty(), "it hit the wall");
    // 275 Explosion × 0.5 + 75 Blunt × 0.02 within minExplosionRadius: no falloff.
    assert_eq!(health(&b, wall), 361.0);
}
