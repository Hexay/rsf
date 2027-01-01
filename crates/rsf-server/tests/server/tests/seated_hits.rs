//! A stab, a bullet and an arrow at a player seated in a turned vehicle, with the game's own prefabs: what stands out of
//! the box only because the seat turned it is hit, what lies past vanilla's limit is not.

use bevy_ecs::prelude::*;
use rsf_physics::v3;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack};

use super::damage_fixture::{Fight, player};
use super::guns_fixture::{AK, RIFLE_AMMO, validate_logs};
use super::harness::Harness;
use super::seats_saved::{HEIGHT, boot};
use super::weapons::{draw_bow,flown, shoot, strike};
use super::weapons_fixture::{ARROW, give_a, hold, rpc};
use crate::deployable::ctx;
use crate::entity::bounds::{position, world_bounds};
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Transform};
use crate::guns::magazine::Magazine;
use crate::math::Vec3;
use crate::truth::{Prefabs, StringPool};
use crate::vehicle::mount::{anchor_position, mount_player};

const HORSE: &str = "assets/content/vehicles/horse/ridablehorse.prefab";
const CAR: &str = "assets/content/vehicles/modularcar/2module_car_spawned.entity.prefab";
const CHAIR: &str = "assets/prefabs/deployable/chair/chair.deployed.prefab";
const MINICOPTER: &str = "assets/content/vehicles/minicopter/minicopter.entity.prefab";
/// With the distances from the rider's axis that only a box turned 45° brings within reach, and that nothing does: the
/// box is 1 m wide, `AntiHackPadding` 0.1 and a `BaseChair`'s 1.
const VEHICLES: [(&str, f32, f32); 4] = [(HORSE, 0.85, 1.05), (CAR, 0.72, 1.05), (CHAIR, 1.65, 1.9), (MINICOPTER, 0.72, 1.05)];
const SWORD: i32 = 1_326_180_354;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shot {
    Stab,
    Bullet,
    Arrow,
}

/// B on the first seat of `path`, which then turns by 45°.
fn seated(path: &str) -> (Fight, Entity, Entity) {
    let mut sim = boot(None);
    let w = sim.world_mut();
    let mut cfg = w.resource::<crate::config::ServerConfig>().clone();
    cfg.combat = Some(std::path::Path::new(super::player_water::OUT).join("combat/26139947/combat.json"));
    let combat = crate::combat::data::from_config(&cfg, w.resource::<StringPool>()).unwrap();
    w.insert_resource(combat);
    let mut f = Fight::joined(Harness::from_sim(sim));
    let b = player(&f.h, 2);
    let w = f.h.sim.world_mut();
    let prefab = w.resource::<Prefabs>().id_of(path).unwrap();
    let at = Vec3::new(40.0, HEIGHT, 0.0);
    let vehicle = crate::entity::spawn::create_entity(w, prefab, at, Vec3::ZERO).unwrap();
    let seat = crate::vehicle::seats_of(w, vehicle).first().copied().unwrap_or(vehicle);
    let anchor = anchor_position(w, seat);
    mount_player(w, b, seat, anchor.into());
    let mut p = w.get_mut::<Player>(b).unwrap();
    // a spawn's own yaw could turn the square box by as much as the seat does
    (p.health, p.transform_yaw) = (100.0, 0.0);
    // after the mount: the rider must not keep the pose it sat down in
    w.get_mut::<Transform>(vehicle).unwrap().rotation.y += 45.0;
    f.b_pos = f.h.sim.world().get::<Transform>(b).unwrap().position;
    f.wait(0.2);
    (f, vehicle, b)
}

fn health(f: &Fight, e: Entity) -> f32 {
    f.h.sim.world().get::<Player>(e).unwrap().health
}

/// A stands west of B, eyes level with the point `out` m west of B's axis, and strikes it; whether B is hurt.
fn hurts(f: &mut Fight, b: Entity, shot: Shot, out: f32) -> (bool, Vec<String>) {
    f.b_pos = f.h.sim.world().get::<Transform>(b).unwrap().position;
    f.a_pos = Vec3::new(f.b_pos.x - out - 1.0, f.b_pos.y - 0.6, f.b_pos.z);
    let a = player(&f.h, 1);
    crate::entity::antihack::teleport(f.h.sim.world_mut(), a, f.a_pos);
    let held = match shot {
        Shot::Stab => arm(f, SWORD),
        Shot::Bullet => arm(f, AK),
        Shot::Arrow => draw_bow(f),
    };
    f.wait(1.0);
    let axis = position(f.h.sim.world(), b).unwrap();
    let hit = axis + v3(-out, 0.9, 0.0);
    let target = ctx::net_id(f.h.sim.world(), b);
    let before = health(f, b);
    let (_, log) = validate_logs(|| match shot {
        Shot::Stab => stab(f, held, target, hit),
        Shot::Bullet => {
            let gun = f.h.sim.world().resource::<NetIndex>().0[&NetId(held)];
            let mut m = f.h.sim.world_mut().get_mut::<Magazine>(gun).unwrap();
            (m.contents, m.ammo_type) = (5, RIFLE_AMMO);
            fly(f, held, RIFLE_AMMO, 375.0, (1.0, 0.6), (target, hit));
        }
        Shot::Arrow => fly(f, held, ARROW, 50.0, (0.75, 0.005), (target, hit)),
    });
    (health(f, b) < before, log)
}

fn arm(f: &mut Fight, itemid: i32) -> u64 {
    let (item, held) = give_a(f, itemid, 1, true);
    hold(f, item, 1.5);
    held
}

fn fly(f: &mut Fight, held: u64, ammo: i32, speed: f32, (gravity, drag): (f32, f32), (target, hit): (u64, rsf_physics::Vec3)) {
    let vel = v3(speed, 0.0, 0.0);
    shoot(f, held, ammo, 1, vel);
    let t = 1.0 / speed;
    let (_, hv) = flown(f, vel, t, gravity, drag);
    let bone = chest(f);
    strike(f, 1, target, bone, hit, hv, t);
}

fn chest(f: &Fight) -> u32 {
    f.h.sim.world().resource::<StringPool>().get("spine3")
}

fn stab(f: &mut Fight, sword: u64, target: u64, hit: rsf_physics::Vec3) {
    let v = |p: rsf_physics::Vec3| Vec3::from(p).proto();
    let attack = PlayerAttack {
        attack: Some(Box::new(Attack {
            point_start: v(v3(f.a_pos.x, f.a_pos.y + 1.5, f.a_pos.z)),
            point_end: v(hit),
            hit_id: NetworkableId(target),
            hit_bone: chest(f),
            hit_position_world: v(hit),
            hit_normal_world: v(v3(-1.0, 0.0, 0.0)),
            hit_normal_local: v(v3(-1.0, 0.0, 0.0)),
            ..Default::default()
        })),
        projectile_id: 0,
    };
    rpc(f, sword, crate::melee::PLAYER_ATTACK, attack.to_bytes().unwrap());
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_hit_on_a_turned_seated_player_counts_to_vanillas_limit() {
    let mut wrong = Vec::new();
    for (path, corner, beyond) in VEHICLES {
        for shot in [Shot::Stab, Shot::Bullet, Shot::Arrow] {
            for (out, lands) in [(corner, true), (beyond, false)] {
                let (mut f, _, b) = seated(path);
                let (hurt, log) = hurts(&mut f, b, shot, out);
                if hurt != lands || (!lands && !log.iter().all(|l| l.contains("too far away"))) {
                    wrong.push(format!("{path} {shot:?} at {out}: hurt {hurt}, {log:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A car's passenger goes where the car goes: their box moves and turns with it.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_passengers_box_follows_the_car() {
    let (mut f, car, b) = seated(CAR);
    f.b_pos = f.h.sim.world().get::<Transform>(b).unwrap().position;
    f.wait(0.2);
    let before = world_bounds(f.h.sim.world(), b).unwrap();
    let mut t = f.h.sim.world_mut().get_mut::<Transform>(car).unwrap();
    t.position.x += 5.0;
    t.rotation.y += 90.0;
    f.wait(0.2);
    let after = world_bounds(f.h.sim.world(), b).unwrap();
    let turn = before.forward.x * after.forward.x + before.forward.y * after.forward.y + before.forward.z * after.forward.z;
    assert!(turn.abs() < 0.05, "turned by 90°: {turn}");
    // the seat stands off the car's axis, so its own turn about it comes on top of the 5 m
    let moved = after.position.x - before.position.x;
    assert!((3.5..6.5).contains(&moved), "moved {moved} m");
}
