//! What a hitched horse's meal and a syringe leave behind, with the game's own prefabs and the client's own commands.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::tick_holding;
use super::horse_hitch::{APPLE, LEFT, Yard};
use super::metabolism_fixture::{SYRINGE, give, rpc};
use super::persist_aboard::{record, saved};
use super::seats_saved::{HEIGHT, boot, entity};
use crate::combat::hurt::Combat;
use crate::entity::bounds::antihack_velocity;
use crate::entity::invoke_handler::InvokeHandler;
use crate::entity::world_item::WorldItem;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::metabolism::medical::USE_OTHER;
use crate::truth::horse::HorseBreeds;
use crate::truth::modifier_defs::Type;
use crate::vehicle::Vehicle;
use crate::vehicle::engine::Engine;

const BREAD: i32 = 281_099_360;

/// Hitched with `n` of `food` in the trough, led once more: it eats.
fn feeding(food: i32, n: i32) -> Yard {
    let mut y = Yard::new();
    y.lead(true);
    y.lead(false);
    assert!(y.hitched());
    stock(&mut y, food, n);
    y.lead(true);
    y
}

fn stock(y: &mut Yard, food: i32, n: i32) {
    let trough = y.trough;
    let w = y.h.sim.world_mut();
    let items = crate::item_create::create(w, food, n).unwrap();
    w.get_mut::<LootInventory>(trough).unwrap().0.items.push(items);
}

fn left(y: &Yard) -> i32 {
    y.h.sim.world().get::<LootInventory>(y.trough).unwrap().0.items.first().map_or(0, |i| i.amount)
}

fn set_health(y: &mut Yard, to: f32) {
    y.h.sim.world_mut().get_mut::<Combat>(y.horse).unwrap().health = to;
}

fn top_speed(w: &World, horse: Entity) -> f32 {
    w.get::<Engine>(horse).unwrap().0.horse.top_speed()
}

/// A replay has no `InvokeHandler`: ours' own clock runs the meals.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_hitched_horse_eats_without_the_handler_too() {
    let mut y = Yard::new();
    y.lead(true);
    y.lead(false);
    stock(&mut y, APPLE, 5);
    y.h.sim.world_mut().remove_resource::<InvokeHandler>();
    y.lead(true);
    y.h.advance(Duration::from_millis(2100));
    assert_eq!(left(&y), 4, "one apple");
    y.h.advance(Duration::from_millis(9000));
    assert!((1..=3).contains(&left(&y)), "it goes on eating: {}", left(&y));
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn an_apple_quickens_the_gallop_for_a_minute_and_across_a_restart() {
    let mut y = Yard::new();
    let (horse, before) = (y.horse, top_speed(y.h.sim.world(), y.horse));
    let slow = antihack_velocity(y.h.sim.world(), horse);
    y.lead(true);
    y.lead(false);
    stock(&mut y, APPLE, 1);
    y.lead(true);
    y.h.advance(Duration::from_millis(2100));
    let w = y.h.sim.world();
    assert_eq!(top_speed(w, horse), before + 2.5);
    assert!(antihack_velocity(w, horse) > slow + 3.0);
    let id = y.id(horse);
    let sav = saved(w);
    let kept = record(&sav, id).horse.as_deref().unwrap().modifiers.clone().unwrap().modifiers;
    assert_eq!((kept.len(), kept[0].r#type, kept[0].value), (1, Type::HORSE_GALLOP_SPEED, 2.5));
    let again = boot(Some(sav));
    assert_eq!(top_speed(again.world(), entity(again.world(), id)), before + 2.5);
    y.h.advance(Duration::from_secs(62));
    assert_eq!(top_speed(y.h.sim.world(), horse), before);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_fed_horse_drops_dung() {
    let mut y = feeding(BREAD, 1);
    y.h.advance(Duration::from_millis(2100));
    let horse = y.horse;
    let w = y.h.sim.world_mut();
    let mut v = w.get_mut::<Vehicle>(horse).unwrap();
    let meals = &mut v.hitch.meals;
    assert_eq!(meals.dung_calories, 150.0);
    // a dung takes half an hour
    meals.dung = 0.999_99;
    y.h.advance(Duration::from_secs(2));
    let w = y.h.sim.world_mut();
    let dung = w.resource::<crate::truth::ItemDefinitions>().by_name("horsedung").unwrap().itemid;
    let breed = w.get::<Engine>(horse).unwrap().0.horse.breed;
    let owner = w.resource::<HorseBreeds>().name(breed).unwrap().to_owned();
    let dropped: Vec<_> = w.query::<&WorldItem>().iter(w).filter(|i| i.0.itemid == dung).map(|i| i.0.clone()).collect();
    assert_eq!(dropped.len(), 1);
    let share = dropped[0].ownership.as_ref().and_then(|o| o.first()).cloned();
    assert!(share.is_none_or(|s| s.username.as_deref() == Some(&owner) && s.reason.as_deref() == Some("ownership.pooped")));
    assert!(w.get::<Vehicle>(horse).unwrap().hitch.meals.dung < 0.1);
}

/// `HorseDecay` waits for `nextDecayTime`: 36 s a calorie, so 18 minutes for an apple.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_meal_puts_the_decay_off() {
    let mut y = feeding(APPLE, 1);
    y.h.advance(Duration::from_millis(2100));
    let horse = y.horse;
    let w = y.h.sim.world_mut();
    let now = crate::determinism::start::time(w);
    // ten minutes since the last ride and the last meal
    w.get_mut::<Engine>(horse).unwrap().0.horse.last_ridden = now - 601.0;
    w.get_mut::<Vehicle>(horse).unwrap().hitch.last_eat = now - 601.0;
    let decay = |w: &mut World| {
        let before = crate::combat::state::health(w, horse);
        assert!(crate::vehicle::decay::run_method(w, horse, crate::vehicle::engine::horse::DECAY));
        before - crate::combat::state::health(w, horse)
    };
    assert_eq!(decay(w), 0.0);
    let next = w.get::<Vehicle>(horse).unwrap().hitch.next_decay;
    assert!((next - now - 1085.0).abs() < 3.0, "{next} at {now}");
    w.get_mut::<Vehicle>(horse).unwrap().hitch.next_decay = now - 1.0;
    assert!(decay(w) > 0.0);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_syringe_heals_and_quickens_a_horse() {
    let mut y = Yard::new();
    let (horse, before) = (y.horse, top_speed(y.h.sim.world(), y.horse));
    let (uid, held) = give(&mut y.h, 1, SYRINGE, 1);
    let at = Vec3::new(LEFT.0 - 1.4, HEIGHT, LEFT.1);
    let (mut ticks, _) = y.h.wake(1, at);
    y.beside();
    for _ in 0..5 {
        y.h.advance(Duration::from_millis(700));
        let hold = tick_holding(&mut ticks, at, Vec3::ZERO, 0, uid);
        y.h.send(1, hold);
    }
    set_health(&mut y, 100.0);
    let target = y.id(horse).to_le_bytes().to_vec();
    y.h.send(1, rpc(held, USE_OTHER, target));
    let w = y.h.sim.world();
    assert_eq!(crate::combat::state::health(w, horse), 160.0);
    assert_eq!(top_speed(w, horse), before + 3.5);
}
