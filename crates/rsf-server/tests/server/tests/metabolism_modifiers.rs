//! The modifiers `PlayerMetabolism.RunMetabolism` reads: values from items.json's teas, pies and darts.

use bevy_ecs::entity::Entity;

use super::damage_fixture::{Fight, player};
use super::metabolism_fixture::*;
use crate::metabolism::Metabolism;
use crate::metabolism::environment::ClimateTemperature;
use crate::modifiers::Modifier;

/// `Player.serverTickInterval` summed to the first metabolism tick past a second.
const DELTA: f32 = 1.0625;

fn setup() -> (Fight, Entity) {
    let f = fight();
    let a = player(&f.h, 1);
    (f, a)
}

/// One modifier per `(ModifierType, value)`, all from a tea.
fn drink(f: &mut Fight, e: Entity, modifiers: &[(i32, f32)]) {
    for &(kind, value) in modifiers {
        let tea = Modifier { source: 0, kind, value, duration: 1200.0, time_remaining: 1200.0 };
        crate::modifiers::get_mut(f.h.sim.world_mut(), e).add(tea, false);
    }
}

fn tick(f: &mut Fight, e: Entity, set: impl FnOnce(&mut Metabolism)) -> Metabolism {
    edit(&mut f.h, e, |m| {
        set(m);
        m.since_tick = 1.0;
    });
    f.h.advance(PERIOD);
    let m = metabolism(&f.h, e);
    assert_eq!(m.since_tick, 0.0, "the tick ran");
    m
}

fn close(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() < 1e-3, "{what}: {got} vs {want}");
}

/// The core settled in `climate` with `modifiers`: 40 ticks move it 212 degrees.
fn settled(climate: f32, modifiers: &[(i32, f32)]) -> f32 {
    let (mut f, a) = setup();
    f.h.sim.world_mut().insert_resource(ClimateTemperature(climate));
    drink(&mut f, a, modifiers);
    (0..40).fold(0.0, |_, _| tick(&mut f, a, |m| m.heartrate.value = 0.05).temperature.value)
}

#[test]
fn warming_and_cooling_teas_both_add_to_the_core_temperature() {
    let bare = settled(15.0, &[]);
    close(settled(15.0, &[(8, 5.0)]) - bare, 5.0, "warming");
    close(settled(15.0, &[(9, 10.0)]) - bare, 10.0, "cooling");
}

#[test]
fn a_warming_tea_holds_the_core_above_its_minimum_and_a_cooling_tea_below_its_maximum() {
    assert!(settled(-60.0, &[]) < -15.0);
    assert_eq!(settled(-60.0, &[(10, -15.0)]), -15.0);
    assert!(settled(60.0, &[]) > 40.0);
    assert_eq!(settled(60.0, &[(11, 40.0)]), 40.0);
}

#[test]
fn a_pork_pie_triples_the_healing_over_time() {
    let (mut f, a) = setup();
    drink(&mut f, a, &[(14, 2.0)]);
    set_health(&mut f.h, a, 70.0);
    let m = tick(&mut f, a, |m| m.pending_health.value = 50.0);
    close(health(&f.h, a) - 70.0, 3.0 * DELTA, "healed");
    close(m.pending_health.value, 50.0 - 3.0 * DELTA, "pending");
}

#[test]
fn a_radiation_dart_doses_its_target() {
    let (mut f, a) = setup();
    drink(&mut f, a, &[(25, 10.0)]);
    let m = tick(&mut f, a, |_| {});
    close(m.radiation_level.value, 10.0, "level");
    let dose = 10.0 * DELTA;
    // DoMetabolismDamage takes its damage off the poison in the same tick
    close(m.radiation_poison.value, dose - (1.0 + dose / 25.0 * 5.0) * (DELTA / 5.0), "poison");
}

#[test]
fn a_beef_pie_makes_room_for_three_quarters_more_calories() {
    let eaten = |modifiers: &[(i32, f32)]| {
        let (mut f, a) = setup();
        drink(&mut f, a, modifiers);
        edit(&mut f.h, a, |m| m.calories.value = 450.0);
        crate::metabolism::consume::apply_change(f.h.sim.world_mut(), a, "Calories", 600.0);
        metabolism(&f.h, a).calories.value
    };
    assert_eq!(eaten(&[]), 500.0);
    assert_eq!(eaten(&[(27, 0.75)]), 875.0);
}
