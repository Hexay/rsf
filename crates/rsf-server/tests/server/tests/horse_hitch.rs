//! A horse hitched to a trough by its rider or leader, with the game's own prefabs and the client's own commands.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::damage_fixture::player;
use super::harness::{A_ID, Harness};
use super::persist_aboard::{record, saved};
use super::seats_saved::{HEIGHT, boot, entity};
use crate::base::flags::{self, RESERVED3, RESERVED16};
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::invoke_handler::{InvokeHandler, Key};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::truth::{Prefabs, StringPool};
use crate::vehicle::Vehicle;
use crate::vehicle::engine::Engine;
use crate::vehicle::horse_hitch::EAT;

const HORSE: &str = "assets/content/vehicles/horse/ridablehorse.prefab";
const TROUGH: &str = "assets/prefabs/deployable/hitch & trough/hitchtrough.deployed.prefab";
pub(super) const APPLE: i32 = 1_548_091_822;
/// `HorseSpotLeft` of a trough at the origin turned by 180 degrees.
pub(super) const LEFT: (f32, f32) = (-0.444_976_8, -1.493_999_5);

pub(super) struct Yard {
    pub h: Harness,
    pub me: Entity,
    pub horse: Entity,
    pub trough: Entity,
}

fn spawn(w: &mut World, path: &str, at: Vec3, yaw: f32) -> Entity {
    let prefab = w.resource::<Prefabs>().id_of(path).unwrap();
    crate::entity::spawn::create_entity(w, prefab, at, Vec3::new(0.0, yaw, 0.0)).unwrap()
}

impl Yard {
    /// A horse 0.2 m from the trough's left spot, facing the trough.
    pub fn new() -> Self {
        let mut sim = boot(None);
        let w = sim.world_mut();
        let trough = spawn(w, TROUGH, Vec3::new(0.0, HEIGHT, 0.0), 180.0);
        let horse = spawn(w, HORSE, Vec3::new(LEFT.0, HEIGHT, LEFT.1 - 0.2), 0.0);
        let mut h = Harness::from_sim(sim);
        h.join(1, A_ID);
        let me = player(&h, 1);
        h.wake(1, Vec3::new(LEFT.0, HEIGHT, LEFT.1 - 2.4));
        Self { h, me, horse, trough }
    }

    pub fn call(&mut self, target: Entity, name: &str, args: Vec<u8>) {
        let w = self.h.sim.world_mut();
        let (entity, name_id) = (ctx::net_id(w, target), w.resource::<StringPool>().get(name));
        self.h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap());
    }

    /// Beside the horse, looking at it, once CallsPerSecond(1)'s last two windows are over.
    pub fn beside(&mut self) {
        self.h.advance(Duration::from_millis(2100));
        let w = self.h.sim.world_mut();
        crate::entity::antihack::teleport(w, self.me, Vec3::new(LEFT.0 - 1.4, HEIGHT, LEFT.1));
        let right = crate::math::unity::builtins::euler3(0.0, 90.0, 0.0);
        crate::entity::player_eyes::set_rotation(w, self.me, right);
    }

    pub fn ride(&mut self) {
        self.beside();
        self.call(self.horse, "RPC_WantsMount", Vec::new());
        assert!(self.h.sim.world().get::<crate::vehicle::Mounted>(self.me).is_some(), "on the horse");
    }

    fn get_off(&mut self) {
        let seat = self.h.sim.world().get::<crate::vehicle::Mounted>(self.me).unwrap().seat;
        self.call(seat, "RPC_WantsDismount", Vec::new());
        assert!(self.h.sim.world().get::<crate::vehicle::Mounted>(self.me).is_none(), "off the horse");
    }

    pub fn lead(&mut self, on: bool) {
        self.beside();
        self.call(self.horse, "SERVER_Lead",vec![u8::from(on)]);
        assert_eq!(flags::has(self.h.sim.world(), self.horse, RESERVED16), on, "led");
    }

    pub fn hitched(&self) -> bool {
        flags::has(self.h.sim.world(), self.horse, RESERVED3)
    }

    fn at(&self) -> Vec3 {
        self.h.sim.world().get::<Transform>(self.horse).unwrap().position
    }

    pub fn id(&self, e: Entity) -> u64 {
        ctx::net_id(self.h.sim.world(), e)
    }
}

/// `ioEntity.genericEntRef1/2` as the disk save has them.
fn spots(w: &World, trough: u64) -> [u64; 2] {
    let sav = saved(w);
    let io = record(&sav, trough).io_entity.as_deref().unwrap();
    [io.generic_ent_ref1.0, io.generic_ent_ref2.0]
}

fn eating(w: &World, horse: Entity) -> bool {
    w.resource::<InvokeHandler>().listed(Key::named(horse, EAT)).is_some()
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_rider_getting_off_hitches_the_horse_and_getting_on_frees_it() {
    let mut y = Yard::new();
    let (horse, trough) = (y.id(y.horse), y.id(y.trough));
    y.ride();
    assert!(!y.hitched());
    y.get_off();
    assert!(y.hitched());
    let at = y.at();
    assert!((at.x - LEFT.0).abs() < 1e-3 && (at.z - LEFT.1).abs() < 1e-3, "on its spot: {at:?}");
    assert_eq!(spots(y.h.sim.world(), trough), [horse, 0]);
    y.ride();
    assert!(!y.hitched());
    assert_eq!(spots(y.h.sim.world(), trough), [0, 0]);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_leader_letting_go_hitches_the_horse_and_it_eats_from_the_next_flag_change() {
    let mut y = Yard::new();
    y.lead(true);
    assert!(!y.hitched());
    y.lead(false);
    assert!(y.hitched());
    let (horse, trough) = (y.horse, y.trough);
    let w = y.h.sim.world_mut();
    let apples = crate::item_create::create(w, APPLE, 3).unwrap();
    w.get_mut::<LootInventory>(trough).unwrap().0.items.push(apples);
    assert!(!eating(w, horse), "hitching alone starts no meal");
    y.lead(true);
    assert!(eating(y.h.sim.world(), horse));
    y.h.advance(Duration::from_millis(2100));
    let w = y.h.sim.world();
    let left = w.get::<LootInventory>(trough).unwrap().0.items[0].amount;
    assert!(left < 3, "an apple is eaten: {left}");
    let (model, meals) = (&w.get::<Engine>(horse).unwrap().0.horse, &w.get::<Vehicle>(horse).unwrap().hitch);
    assert!(model.max_stamina > 30.0 && model.stamina > 30.0, "{} / {}", model.stamina, model.max_stamina);
    let now = crate::determinism::start::time(w);
    assert!(meals.last_eat <= now && meals.last_eat > now - 5.0 && meals.next_decay > now + 5.0 && meals.next_eat > meals.last_eat + 2.0, "{meals:?}");
}

/// An apple's `Health` 2, times 4, on top of what the horse has; never above `MaxHealth`.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn an_apple_heals_a_hurt_horse_by_eight() {
    for (before, after) in [(100.0, 108.0), (398.0, 400.0)] {
        let mut y = Yard::new();
        y.lead(true);
        y.lead(false);
        let (horse, trough) = (y.horse, y.trough);
        let w = y.h.sim.world_mut();
        let apple = crate::item_create::create(w, APPLE, 1).unwrap();
        w.get_mut::<LootInventory>(trough).unwrap().0.items.push(apple);
        y.lead(true);
        y.h.sim.world_mut().get_mut::<crate::combat::hurt::Combat>(horse).unwrap().health = before;
        y.h.advance(Duration::from_millis(2100));
        assert_eq!(crate::combat::state::health(y.h.sim.world(), horse), after);
    }
}

/// `BaseCombatEntity.Heal` of what is no player: the magnet crane's self heal is `Heal(1000)`.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_crane_heals_on_top_of_its_health_up_to_its_maximum() {
    let mut sim = boot(None);
    let w = sim.world_mut();
    let crane = spawn(w, "assets/content/vehicles/crane_magnet/magnetcrane.entity.prefab", Vec3::new(0.0, HEIGHT, 0.0), 0.0);
    let max = crate::combat::max_health::max_health(w, crane);
    w.get_mut::<crate::combat::hurt::Combat>(crane).unwrap().health = 100.0;
    crate::metabolism::update::heal(w, crane, 50.0);
    assert_eq!(crate::combat::state::health(w, crane), 150.0);
    crate::metabolism::update::heal(w, crane, max);
    assert_eq!(crate::combat::state::health(w, crane), max);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_hitched_horse_is_hitched_after_a_restart_and_free_once_the_trough_is_gone() {
    let mut y = Yard::new();
    let (horse, trough) = (y.id(y.horse), y.id(y.trough));
    y.ride();
    y.get_off();
    let mut again = boot(Some(saved(y.h.sim.world())));
    let w = again.world_mut();
    let (h, t) = (entity(w, horse), entity(w, trough));
    assert_eq!(w.get::<Vehicle>(h).unwrap().hitch.trough, Some(t));
    assert!(flags::has(w, h, RESERVED3));
    assert_eq!(spots(w, trough), [horse, 0]);
    crate::entity::kill::kill(w, t);
    assert!(!flags::has(w, h, RESERVED3));
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_dead_horse_leaves_its_spot() {
    let mut y = Yard::new();
    let trough = y.id(y.trough);
    y.ride();
    y.get_off();
    assert!(y.hitched());
    super::horse_corpse::shoot(&mut y);
    assert_eq!(spots(y.h.sim.world(), trough), [0, 0]);
    let c = super::horse_corpse::corpse(&mut y).expect("a corpse");
    assert!(flags::has(y.h.sim.world(), c, RESERVED3), "SetupCorpse copies the flags before TryLeaveHitch");
}
