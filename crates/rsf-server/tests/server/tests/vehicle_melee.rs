//! A sword on horses, vehicles and a workbench, through `BaseMelee.PlayerAttack` and with the game's own prefabs.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack};

use super::damage_fixture::player;
use super::harness::{A_ID, Harness, tick_holding};
use super::metabolism_fixture::{give, rpc};
use super::seats_saved::{HEIGHT, boot};
use crate::combat::damage::BULLET;
use crate::deployable::ctx;
use crate::entity::bounds::{antihack_velocity, world_bounds};
use crate::entity::player::Player;
use crate::gather::give::create;
use crate::math::Vec3;
use crate::melee::PLAYER_ATTACK;
use crate::truth::{ItemDefinitions, Prefabs, StringPool};
use crate::vehicle::base_vehicle::owner::{clear_owner_entry, setup_owner};
use crate::vehicle::engine::Engine;
use crate::vehicle::horse_inventory::{HorseInventories, equipment_update};

const HORSE: &str = "assets/content/vehicles/horse/ridablehorse.prefab";
const MINICOPTER: &str = "assets/content/vehicles/minicopter/minicopter.entity.prefab";
const RAM: &str = "assets/content/vehicles/siegeweapons/batteringram/batteringram.entity.prefab";
const MOTORBIKE: &str = "assets/content/vehicles/bikes/motorbike.prefab";
const TARGETS: [&str; 10] = [
    HORSE,
    MINICOPTER,
    RAM,
    "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab",
    MOTORBIKE,
    "assets/content/vehicles/bikes/pedalbike.prefab",
    "assets/content/vehicles/snowmobiles/snowmobile.prefab",
    "assets/content/vehicles/crane_magnet/magnetcrane.entity.prefab",
    "assets/content/vehicles/modularcar/2module_car_spawned.entity.prefab",
    "assets/prefabs/deployable/tier 1 workbench/workbench1.deployed.prefab",
];
const SWORD: i32 = 1_326_180_354;

struct Fencer {
    h: Harness,
    me: Entity,
    item: u64,
    sword: u64,
}

fn spawn(w: &mut World, path: &str, x: f32) -> Entity {
    let prefab = w.resource::<Prefabs>().id_of(path).unwrap();
    crate::entity::spawn::create_entity(w, prefab, Vec3::new(x, HEIGHT, 0.0), Vec3::ZERO).unwrap()
}

impl Fencer {
    fn new(targets: &[&str]) -> (Self, Vec<Entity>) {
        let log = std::env::var("RUST_LOG").unwrap_or_else(|_| "error,rsf_server::validate=debug".into());
        let _ = tracing_subscriber::fmt().with_env_filter(log).with_ansi(false).with_test_writer().try_init();
        let mut sim = boot(None);
        let w = sim.world_mut();
        let spawned = (1u8..).zip(targets).map(|(i, p)| spawn(w, p, f32::from(i) * 40.0)).collect();
        let mut h = Harness::from_sim(sim);
        h.join(1, A_ID);
        let me = player(&h, 1);
        let (item, sword) = give(&mut h, 1, SWORD, 1);
        (Self { h, me, item, sword }, spawned)
    }

    /// Strikes the lower -x -z corner of `target`'s bounds, `out` metres outside them, from a metre away.
    fn strike(&mut self, target: Entity, out: f32) {
        let b = world_bounds(self.h.sim.world(), target).unwrap();
        let hit = b.position - b.right * (b.extents.x + out) - b.up * (b.extents.y * 0.9) - b.forward * (b.extents.z * 0.9);
        let at = Vec3::new(hit.x - 1.0, hit.y - 1.5, hit.z);
        let (mut ticks, _) = self.h.wake(1, at);
        crate::entity::antihack::teleport(self.h.sim.world_mut(), self.me, at);
        for _ in 0..4 {
            self.h.advance(Duration::from_millis(700));
            let hold = tick_holding(&mut ticks, at, Vec3::ZERO, 0, self.item);
            self.h.send(1, hold);
        }
        let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z).proto();
        let attack = PlayerAttack {
            attack: Some(Box::new(Attack {
                point_start: v(at.x, at.y + 1.5, at.z),
                point_end: v(hit.x, hit.y, hit.z),
                hit_id: NetworkableId(ctx::net_id(self.h.sim.world(), target)),
                hit_position_world: v(hit.x, hit.y, hit.z),
                hit_normal_world: v(-1.0, 0.0, 0.0),
                hit_normal_local: v(-1.0, 0.0, 0.0),
                ..Default::default()
            })),
            projectile_id: 0,
        };
        self.h.send(1, rpc(self.sword, PLAYER_ATTACK, attack.to_bytes().unwrap()));
    }

    fn hurt_by_me(&mut self, target: Entity) -> bool {
        crate::combat::state::state(self.h.sim.world_mut(), target).last_attacker == Some(self.me)
    }

    fn health(&self, e: Entity) -> f32 {
        crate::combat::state::health(self.h.sim.world(), e)
    }
}

/// `IsOnMovingObject` and `ValidateMeleeColliderAntihack`: a hit on the bounds counts where no collider is.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_sword_reaches_every_vehicle_at_the_edge_of_its_bounds() {
    let (mut f, targets) = Fencer::new(&TARGETS);
    let missed: Vec<_> = TARGETS.iter().zip(&targets).filter(|&(_, &t)| {
        f.strike(t, 0.0);
        !f.hurt_by_me(t)
    }).map(|(p, _)| p).collect();
    assert!(missed.is_empty(), "untouched: {missed:?}");
}

/// What a hit on a seated player is measured against turns with the seat.
/// TODO(exact): not on a horse, whose saddle hangs on a bone ours doesn't animate (`rider_pose::world_rotation`).
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_seated_players_bounds_turn_with_the_seat() {
    let paths = [
        "assets/prefabs/deployable/chair/chair.deployed.prefab",
        "assets/content/vehicles/boats/rowboat/rowboat.prefab",
        "assets/content/vehicles/siegeweapons/ballista/ballista.entity.prefab",
        "assets/content/vehicles/snowmobiles/snowmobile.prefab",
        MINICOPTER,
        HORSE,
        MOTORBIKE,
        "assets/content/vehicles/bikes/pedalbike.prefab",
    ];
    let (mut f, vehicles) = Fencer::new(&paths);
    let (me, w) = (f.me, f.h.sim.world_mut());
    let forward = |w: &World| world_bounds(w, me).unwrap().forward;
    let mut stuck = Vec::new();
    for (path, v) in paths.iter().zip(vehicles) {
        let seat = crate::vehicle::seats_of(w, v).first().copied().unwrap_or(v);
        let anchor = crate::vehicle::mount::anchor_position(w, seat);
        crate::vehicle::mount::mount_player(w, me, seat, anchor.into());
        let before = forward(w);
        w.get_mut::<crate::entity::Transform>(v).unwrap().rotation.y += 90.0;
        let after = forward(w);
        if before.x * after.x + before.y * after.y + before.z * after.z > 0.5 {
            stuck.push(*path);
        }
        crate::vehicle::dismount::dismount_player(w, me, seat, None);
    }
    assert_eq!(stuck, [HORSE]);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_sword_takes_a_horses_health() {
    let (mut f, t) = Fencer::new(&[HORSE]);
    let full = f.health(t[0]);
    f.strike(t[0], 0.0);
    assert_eq!(full - f.health(t[0]), 50.0);
}

/// `AntiHackVelocity` widens the bounds by what the target may have moved since the client saw it.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_hit_beside_a_fast_target_counts() {
    let (mut f, t) = Fencer::new(&[HORSE, RAM]);
    for &t in &t {
        f.strike(t, 0.8);
    }
    let speeds: Vec<_> = t.iter().map(|&t| antihack_velocity(f.h.sim.world(), t)).collect();
    assert!(speeds[0] > 14.0 && speeds[1] >= 30.0, "{speeds:?}");
    assert!(f.hurt_by_me(t[0]) && f.hurt_by_me(t[1]));
}

/// `BaseVehicle.OnAttacked`: what its owner left in a safe zone takes no damage there.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn an_owned_vehicle_in_its_safe_area_is_unhurt() {
    unhurt_while_safe(MOTORBIKE);
}

/// `HotAirBalloon.OnAttacked`'s own copy of the rule.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn an_owned_balloon_in_its_safe_area_is_unhurt() {
    unhurt_while_safe("assets/prefabs/deployable/hot air balloon/hotairballoon.prefab");
}

fn unhurt_while_safe(prefab: &str) {
    let (mut f, t) = Fencer::new(&[prefab]);
    let (v, full) = (t[0], f.health(t[0]));
    let at = crate::entity::bounds::world_frame(f.h.sim.world(), v).0;
    setup_owner(f.h.sim.world_mut(), v, f.me, at, 50.0);
    f.strike(v, 0.0);
    assert!(f.hurt_by_me(v), "the attack went through");
    assert_eq!(f.health(v), full);
    clear_owner_entry(f.h.sim.world_mut(), v);
    f.strike(v, 0.0);
    assert!(f.health(v) < full);
}

/// `EquipmentUpdate`: armour's `animalProtection` and speed, shoes' speed.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_horses_gear_protects_it_and_changes_its_speed() {
    let (mut f, t) = Fencer::new(&[HORSE]);
    let (horse, full) = (t[0], f.health(t[0]));
    let bare = speed(&f, horse);
    dress(f.h.sim.world_mut(), horse, &["horse.armor.roadsign"]);
    assert!(speed(&f, horse) < bare);
    f.strike(horse, 0.0);
    assert_eq!(full - f.health(horse), 37.5);
    dress(f.h.sim.world_mut(), horse, &["horse.shoes.advanced"]);
    assert!(speed(&f, horse) > bare);
}

fn speed(f: &Fencer, horse: Entity) -> f32 {
    f.h.sim.world().get::<Engine>(horse).unwrap().0.horse.top_speed()
}

fn dress(w: &mut World, horse: Entity, gear: &[&str]) {
    let items: Vec<_> = gear.iter().map(|name| {
        let id = w.resource::<ItemDefinitions>().by_name(name).unwrap().itemid;
        create(w, id, 1).unwrap()
    }).collect();
    let equipment = &mut w.get_mut::<HorseInventories>(horse).unwrap().1;
    equipment.items.clear();
    for i in items {
        equipment.insert(i).unwrap();
    }
    equipment_update(w, horse);
}

/// `Bike.ScaleDamageForPlayer`: the rider is behind the bike's `riderProtection`.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_bike_protects_its_rider() {
    let (mut f, t) = Fencer::new(&[MOTORBIKE]);
    let shot = |f: &mut Fencer| {
        let w = f.h.sim.world_mut();
        let before = w.get::<Player>(f.me).unwrap().health;
        crate::combat::hurt_call::hurt_amount(w, f.me, 10.0, BULLET, None, true);
        before - w.get::<Player>(f.me).unwrap().health
    };
    let w = f.h.sim.world_mut();
    let seat = crate::vehicle::base_vehicle::all_mount_points(w, t[0])[0].0;
    let (id, at) = (ctx::net_id(w, seat), crate::entity::bounds::position(w, seat).unwrap());
    f.h.wake(1, Vec3::new(at.x, HEIGHT, at.z + 1.0));
    crate::entity::antihack::teleport(f.h.sim.world_mut(), f.me, Vec3::new(at.x, at.y, at.z + 1.0));
    let on_foot = shot(&mut f);
    let name = f.h.sim.world().resource::<StringPool>().get("RPC_WantsMount");
    f.h.send(1, rpc(id, name, Vec::new()));
    f.h.advance(Duration::from_millis(100));
    assert_eq!(crate::vehicle::mount::mounted_on(f.h.sim.world(), seat), Some(f.me));
    let mounted = shot(&mut f);
    assert!(on_foot > 0.0 && mounted > 0.0 && mounted < on_foot, "{on_foot} on foot, {mounted} riding");
}
