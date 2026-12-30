//! Bows, throws and melee on players (tests::weapons_fixture, 26139947 data): BowReload and an
//! arrow through the projectile path into a player (Damage.Arrow) that stays stuck in them; an
//! arrow in the ground picked up again or broken; the rock thrown (CLProject) landing as its
//! item; a spear's melee hit on armour.

use rsf_physics::Vec3 as PVec3;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    Attack, PlayerAttack, PlayerProjectileAttack, ProjectileShoot, ProjectileShootProjectile,
};

use super::damage_fixture::{Fight, SPINE2, player};
use super::harness::B_ID;
use super::weapons_fixture::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::guns::magazine::Magazine;
use crate::net::NetCommand;
use crate::weapons::world_object::{Parented, flags};

fn v(p: PVec3) -> rsf_proto::generated::unityengine::Vector3 {
    rsf_proto::generated::unityengine::Vector3 {
        x: p.x,
        y: p.y,
        z: p.z,
    }
}

fn eyes(f: &Fight) -> PVec3 {
    rsf_physics::v3(f.a_pos.x, f.a_pos.y + 1.5, f.a_pos.z)
}

/// `CLProject` of projectile `id` from A's eyes with `vel`.
pub fn shoot(f: &mut Fight, held: u64, ammo: i32, id: i32, vel: PVec3) -> Vec<NetCommand> {
    let s = ProjectileShoot {
        ammo_type: ammo,
        projectiles: vec![ProjectileShootProjectile {
            projectile_id: id,
            start_pos: v(eyes(f)),
            start_vel: v(vel),
            seed: 7,
        }],
    };
    rpc(f, held, crate::guns::CL_PROJECT, s.to_bytes().unwrap())
}

/// Where projectile `vel` from A's eyes is after `t` s (gravity × `gravity`, `drag`), and its
/// velocity there.
pub fn flown(f: &Fight, vel: PVec3, t: f32, gravity: f32, drag: f32) -> (PVec3, PVec3) {
    let (mut p, mut vel, mut part) = (eyes(f), vel, 0.0);
    let g = crate::guns::math::GRAVITY * gravity;
    crate::guns::math::simulate(&mut p, &mut vel, &mut part, t, g, drag);
    (p, vel)
}

/// `OnProjectileAttack` of `id` hitting `target` (0: the world) on `bone` at `hit`.
pub fn strike(f: &mut Fight, id: i32, target: u64, bone: u32, hit: PVec3, vel: PVec3, t: f32) -> Vec<NetCommand> {
    let start = eyes(f);
    let a = PlayerProjectileAttack {
        player_attack: Some(Box::new(PlayerAttack {
            attack: Some(Box::new(Attack {
                point_start: v(start),
                point_end: v(hit),
                hit_id: NetworkableId(target),
                hit_bone: bone,
                hit_position_world: v(hit),
                hit_position_local: v(rsf_physics::v3(-0.3, 1.5, 0.0)),
                hit_normal_world: v(rsf_physics::v3(-1.0, 0.0, 0.0)),
                hit_normal_local: v(rsf_physics::v3(-1.0, 0.0, 0.0)),
                ..Default::default()
            })),
            projectile_id: id,
        })),
        hit_velocity: v(vel),
        hit_distance: crate::entity::tick_history::magnitude(hit - start),
        travel_time: t,
    };
    let shooter = f.h.sim.world().get::<Networkable>(player(&f.h, 1)).unwrap().id.0;
    rpc(f, shooter, crate::guns::ON_PROJECTILE_ATTACK, a.to_bytes().unwrap())
}

pub fn world_items(f: &mut Fight) -> Vec<(bevy_ecs::entity::Entity, WorldItem)> {
    let w = f.h.sim.world_mut();
    w.query::<(bevy_ecs::entity::Entity, &WorldItem)>()
        .iter(w)
        .map(|(e, i)| (e, i.clone()))
        .collect()
}

fn amount(f: &Fight, itemid: i32) -> i32 {
    let w = f.h.sim.world();
    let inv = w.get::<PlayerInventory>(player(&f.h, 1)).unwrap();
    inv.containers.0.iter().flat_map(|c| &c.items).filter(|i| i.itemid == itemid).map(|i| i.amount).sum()
}

fn b_health(f: &Fight) -> f32 {
    f.b_health()
}

pub const SPINE3: u32 = 1_031_402_764;

fn archer(arrow_break: f32) -> (Fight, u64) {
    let mut f = fight(arrow_break);
    let held = draw_bow(&mut f);
    (f, held)
}

/// A bow in hand and drawn: reloaded with `BowReload` from 10 arrows in the main inventory.
pub fn draw_bow(f: &mut Fight) -> u64 {
    let (bow, held) = give_a(f, BOW, 1, true);
    give_a(f, ARROW, 10, false);
    hold(f, bow, 1.2);
    rpc(f, held, crate::weapons::bow::BOW_RELOAD, Vec::new());
    held
}

#[test]
fn bow_reload_fills_the_magazine_and_the_arrow_sticks_in_the_player_it_hurts() {
    let (mut f, held) = archer(0.0);
    let w = f.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(held)];
    assert_eq!(w.get::<Magazine>(e).unwrap().contents, 1);
    assert_eq!(amount(&f, ARROW), 9);
    let vel = rsf_physics::v3(50.0, 0.0, 0.0);
    shoot(&mut f, held, ARROW, 1, vel);
    let w = f.h.sim.world();
    assert_eq!(w.get::<Magazine>(w.resource::<NetIndex>().0[&NetId(held)]).unwrap().contents, 0);
    let (hit, hv) = flown(&f, vel, 0.014, 0.75, 0.005);
    strike(&mut f, 1, B_ID, SPINE3, hit, hv, 0.014);
    // 50 Arrow at 0.7 m (inside damageDistances.x), chest: Damage.Arrow falls back to ×1.
    assert_eq!(b_health(&f), 5.0);
    let stuck = world_items(&mut f);
    assert_eq!(stuck.len(), 1, "the arrow stays in the world");
    let w = f.h.sim.world();
    let (e, item) = &stuck[0];
    assert_eq!((item.0.itemid, item.0.amount), (ARROW, 1));
    let p = w.get::<Parented>(*e).expect("stuck in B");
    assert_eq!((p.parent, p.bone), (f.b(), SPINE3));
    assert!(flags::has(w, *e, flags::RESERVED1));
    // Its network form: parented to B's bone at the hit's local position (StickIn's Reserved1).
    let info = crate::entity::save::SaveInfo {
        for_connection: crate::net::ConnId(1),
        time: 0.0,
        frame: 0,
        real: None,
        for_disk: false,
    };
    let snap = crate::entity::save::save(w, *e, info).unwrap();
    let parent = snap.parent.as_deref().unwrap();
    assert_eq!((parent.uid.0, parent.bone), (B_ID, SPINE3));
    let be = snap.base_entity.as_deref().unwrap();
    assert_eq!((be.pos.x, be.pos.y, be.flags), (-0.3, 1.5, flags::RESERVED1));
}

/// Fires an arrow along +x and reports it hitting the ground 5 m out.
fn arrow_into_ground(f: &mut Fight, held: u64) -> PVec3 {
    let vel = rsf_physics::v3(50.0, 0.0, 0.0);
    shoot(f, held, ARROW, 3, vel);
    let (hit, hv) = flown(f, vel, 0.1, 0.75, 0.005);
    strike(f, 3, 0, 0, hit, hv, 0.1);
    hit
}

#[test]
fn an_arrow_in_the_ground_stays_where_it_hit_and_can_be_picked_up() {
    let (mut f, held) = archer(0.0);
    let hit = arrow_into_ground(&mut f, held);
    let items = world_items(&mut f);
    assert_eq!(items.len(), 1);
    let (e, _) = items[0];
    let w = f.h.sim.world();
    let at: PVec3 = w.get::<Transform>(e).unwrap().position.into();
    assert_eq!(at, hit);
    assert!(w.get::<Parented>(e).is_none(), "the world has no entity to parent to");
    let id = w.get::<Networkable>(e).unwrap().id.0;
    // Walk up to it, then Pickup.
    let p = player(&f.h, 1);
    f.a_pos = crate::math::Vec3::new(hit.x - 1.0, f.a_pos.y, hit.z);
    crate::entity::antihack::teleport(f.h.sim.world_mut(), p, f.a_pos);
    f.wait(0.5);
    rpc(&mut f, id, crate::loot::pickup::PICKUP, Vec::new());
    assert_eq!(amount(&f, ARROW), 10, "9 left + the one picked up");
    assert!(world_items(&mut f).is_empty());
}

#[test]
fn a_broken_arrow_leaves_nothing() {
    let (mut f, held) = archer(1.0);
    arrow_into_ground(&mut f, held);
    assert!(world_items(&mut f).is_empty(), "breakProbability 1: gibbed at once");
}

/// The rock thrown along +x at 18 m/s (`CLProject` on its held entity).
fn throw_rock(f: &mut Fight) -> PVec3 {
    let vel = rsf_physics::v3(18.0, 0.0, 0.0);
    shoot(f, super::damage_fixture::A_ROCK_HELD, 0, 5, vel);
    vel
}

#[test]
fn a_thrown_rock_leaves_the_belt_lands_as_its_item_and_is_picked_up() {
    let mut f = fight(0.1);
    let vel = throw_rock(&mut f);
    assert_eq!(amount(&f, ROCK), 0, "the whole stack left the inventory");
    let (hit, hv) = flown(&f, vel, 0.25, 1.0, 0.8);
    strike(&mut f, 5, 0, 0, hit, hv, 0.25);
    let items = world_items(&mut f);
    assert_eq!(items.len(), 1);
    let (e, item) = items[0].clone();
    assert_eq!(item.0.itemid, ROCK);
    // Projectile.conditionLoss 0.04 × 100 off the recycled item.
    assert_eq!(item.0.condition.unwrap().0, 96.0);
    assert_eq!(item.0.held_entity, super::damage_fixture::A_ROCK_HELD, "the same item and held entity");
    let w = f.h.sim.world();
    assert!(w.get::<Parented>(e).is_none() && !flags::has(w, e, flags::RESERVED1), "loose, not stuck");
    let id = w.get::<Networkable>(e).unwrap().id.0;
    let p = player(&f.h, 1);
    f.a_pos = crate::math::Vec3::new(hit.x - 1.0, f.a_pos.y, hit.z);
    crate::entity::antihack::teleport(f.h.sim.world_mut(), p, f.a_pos);
    f.wait(0.5);
    rpc(&mut f, id, crate::loot::pickup::PICKUP, Vec::new());
    assert_eq!(amount(&f, ROCK), 1);
}

#[test]
fn a_thrown_rock_hurts_by_damage_throwable_and_a_too_fast_throw_is_refused() {
    let mut f = fight(0.1);
    let vel = throw_rock(&mut f);
    let (hit, hv) = flown(&f, vel, 0.04, 1.0, 0.8);
    strike(&mut f, 5, B_ID, super::damage_fixture::HEAD, hit, hv, 0.04);
    // 10 Blunt, head: Damage.Throwable ×1.5.
    assert_eq!(b_health(&f), 40.0);
    assert_eq!(world_items(&mut f).len(), 1, "the rock drops where it hit");
    // Thrown at 40 m/s (> 18 × 1.5): logged and refused, but gone from the belt all the same.
    let mut g = fight(0.1);
    let (_, logs) = super::guns_fixture::validate_logs(|| {
        shoot(&mut g, super::damage_fixture::A_ROCK_HELD, 0, 6, rsf_physics::v3(40.0, 0.0, 0.0))
    });
    assert!(logs.iter().any(|l| l.contains("Velocity (rock.entity with 40")), "{logs:?}");
    assert_eq!(amount(&g, ROCK), 0);
}

#[test]
fn a_spear_thrust_on_a_jacket_is_twenty_five_stab_less_the_armor() {
    let mut f = fight(0.1);
    let (spear, held) = give_a(&mut f, SPEAR, 1, true);
    hold(&mut f, spear, 1.2);
    let b = f.b();
    {
        let w = f.h.sim.world_mut();
        let def = w.resource::<crate::truth::ItemDefinitions>().get(super::damage_fixture::JACKET).unwrap().clone();
        let uid = w.resource_mut::<crate::entity::NetIds>().take().0;
        let mut inv = w.get_mut::<PlayerInventory>(b).unwrap();
        inv.containers.0[crate::item::moves::WEAR].insert(crate::item::Item::new(uid, &def, 1, 0)).unwrap();
    }
    let (a, bp) = (f.a_pos, f.b_pos);
    let hit = rsf_physics::v3(bp.x - 0.3, bp.y + 1.2, bp.z);
    let attack = PlayerAttack {
        attack: Some(Box::new(Attack {
            point_start: v(rsf_physics::v3(a.x, a.y + 1.5, a.z)),
            point_end: v(hit),
            hit_id: NetworkableId(B_ID),
            hit_bone: SPINE2,
            hit_position_world: v(hit),
            hit_position_local: v(rsf_physics::v3(-0.3, 1.2, 0.0)),
            hit_normal_world: v(rsf_physics::v3(-1.0, 0.0, 0.0)),
            hit_normal_local: v(rsf_physics::v3(-1.0, 0.0, 0.0)),
            ..Default::default()
        })),
        projectile_id: 0,
    };
    rpc(&mut f, held, crate::melee::PLAYER_ATTACK, attack.to_bytes().unwrap());
    // 25 Stab × (1 − wood_armor Stab 0.4).
    assert_eq!(b_health(&f), 40.0);
}

#[test]
fn a_weapon_mods_item_entity_saves_as_a_projectile_weapon_mod() {
    let mut f = fight(0.0);
    let (_, held) = give_a(&mut f, SILENCER, 1, false);
    let w = f.h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(held)];
    let info = crate::entity::save::SaveInfo {
        for_connection: crate::net::ConnId(1),
        time: 0.0,
        frame: 0,
        real: None,
        for_disk: true,
    };
    let snap = crate::entity::save::save(w, e, info).unwrap();
    assert!(snap.held_entity.is_none());
    assert_eq!(snap.projectile_weapon_mod.as_deref().map(|m| m.zoom_level), Some(0));
}
