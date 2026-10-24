//! Melee damage to building blocks on the building fixture: a twig block takes 10 Blunt through
//! BlockTwig (Blunt 0.8, protection.json 26139947) = 2 a hit; the foundation shot to 0 gibs and
//! its unsupported wall collapses.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::{QueryFilter, Vec3, v3 as pv3};
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack};

use super::building::{aim_socket, builder, eyes, foundation, h, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::{A_ID, packets, tick_holding};
use crate::combat::hurt::Combat;
use crate::entity::inventory::update_active_item;
use crate::entity::{NetId, NetIndex};
use crate::melee::PLAYER_ATTACK;
use crate::truth::Protections;
use crate::truth::fields::damage_type;
use crate::truth::protection::Protection;

const ROCK: u64 = A_ID + 4;
const ROCK_HELD: u64 = A_ID + 5;

fn twig_protection(b: &mut Builder) {
    let w = b.h.sim.world_mut();
    let mut p = [0.0; crate::truth::fields::DAMAGE_TYPES];
    for (t, a) in [
        ("Blunt", 0.8),
        ("Slash", 0.8),
        ("Stab", 0.8),
        ("Generic", 0.95),
    ] {
        p[damage_type(t).unwrap()] = a;
    }
    w.resource_mut::<Protections>()
        .insert("BlockTwig", Protection(p));
    let mut defs = w.resource_mut::<crate::building::defs::BuildingDefs>();
    for g in defs.grades.iter_mut().filter(|g| g.grade == 0) {
        g.damage_protection = Some("BlockTwig".into());
    }
}

fn entity(b: &Builder, id: u64) -> Option<Entity> {
    b.h.sim
        .world()
        .resource::<NetIndex>()
        .0
        .get(&NetId(id))
        .copied()
}

fn health(b: &Builder, id: u64) -> f32 {
    b.h.sim
        .world()
        .get::<Combat>(entity(b, id).unwrap())
        .unwrap()
        .health
}

/// The rock in hand, the player at `(x, h(x), z)`, past the deploy cooldown.
fn take_rock(b: &mut Builder, x: f32, z: f32) -> rsf_net::TickStream {
    let p = b.player();
    let at = crate::math::Vec3::new(x, h(x), z);
    crate::entity::antihack::teleport(b.h.sim.world_mut(), p, at);
    update_active_item(b.h.sim.world_mut(), p, ROCK);
    let mut s = rsf_net::TickStream::default();
    b.h.send(
        1,
        tick_holding(&mut s, at, crate::math::Vec3::ZERO, 0, ROCK),
    );
    b.h.advance(Duration::from_millis(1500));
    s
}

/// A swing from the eyes at `target` through `aim`, landing where the ray meets its collider.
fn swing(b: &mut Builder, s: &mut rsf_net::TickStream, target: u64, aim: Vec3) -> Vec<Packet> {
    let o = eyes(b);
    let d = (aim - o).normalize_or_zero();
    let hit =
        b.h.sim
            .world()
            .resource::<crate::physics::Physics>()
            .world
            .raycast(o, d, 5.0, &QueryFilter::mask(1 << 21))
            .expect("the ray meets the block")
            .point;
    let v = |p: Vec3| rsf_proto::generated::unityengine::Vector3 {
        x: p.x,
        y: p.y,
        z: p.z,
    };
    let attack = PlayerAttack {
        attack: Some(Box::new(Attack {
            point_start: v(o),
            point_end: v(hit),
            hit_id: NetworkableId(target),
            hit_position_world: v(hit),
            hit_normal_world: v(-d),
            hit_normal_local: v(-d),
            ..Default::default()
        })),
        projectile_id: 0,
    };
    let msg = RpcMessage {
        entity: ROCK_HELD,
        name_id: PLAYER_ATTACK,
        args: attack.to_bytes().unwrap(),
    };
    let p: crate::math::Vec3 = (o - pv3(0.0, 1.5, 0.0)).into();
    let mut out =
        b.h.send(1, tick_holding(s, p, crate::math::Vec3::ZERO, 0, ROCK));
    out.extend(b.h.send(1, msg.encode().unwrap()));
    out.extend(b.h.advance(Duration::from_millis(1400)));
    packets(&out, 1)
}

#[test]
fn a_twig_foundation_shot_to_zero_gibs_and_its_wall_collapses() {
    let mut b = builder(0.0, 0.0, &[]);
    twig_protection(&mut b);
    b.give_main("wood", 100);
    let f = foundation(&mut b);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(
        &b,
        WALL,
        id_of(&f),
        "foundation/sockets/wall-female/1",
        fp,
        fq,
        pv3(0.0, 0.0, -1.5),
    );
    let wall = id_of(&snapshot(&b.place(held, &m), WALL).expect("a wall"));
    let f = id_of(&f);
    // The wall stands on the foundation's west edge (x = 2.5).
    let mut s = take_rock(&mut b, 1.8, 0.0);
    let before = health(&b, wall);
    swing(&mut b, &mut s, wall, pv3(2.5, h(4.0) + 1.0, 0.0));
    assert_eq!(health(&b, wall), before - 2.0, "10 Blunt × (1 − 0.8)");
    // North of the foundation, onto its top face (flush with the terrain).
    let mut s = take_rock(&mut b, 4.0, 2.0);
    let mut hits = 0;
    let mut destroyed = Vec::new();
    while entity(&b, f).is_some() && hits < 40 {
        destroyed = swing(&mut b, &mut s, f, pv3(4.0, h(4.0) - 0.5, 1.0));
        hits += 1;
    }
    assert!(
        entity(&b, f).is_none(),
        "the foundation stands after {hits} hits"
    );
    assert!(destroyed.iter().any(|p| matches!(
        p,
        Packet::EntityDestroy(d) if d.id == f && d.mode == rsf_net::DestroyMode::GIB
    )));
    b.h.advance(Duration::from_millis(500));
    assert!(entity(&b, wall).is_none(), "the unsupported wall stands");
}
