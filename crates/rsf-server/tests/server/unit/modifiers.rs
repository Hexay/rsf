//! Vanilla numbers from build 26139947's teas (items.json `ItemModConsumable.modifiers`).

use rsf_server::modifiers::*;
use rsf_server::modifiers::{save, tick};

fn def(kind: i32, source: i32, value: f32, duration: f32) -> ModifierDef {
    ModifierDef { kind, source, value, duration }
}

const WOODTEA: ModifierDef = ModifierDef { kind: Type::WOOD_YIELD, source: Source::TEA, value: 0.5, duration: 1800.0 };
const WOODTEA_PURE: ModifierDef = ModifierDef { kind: Type::WOOD_YIELD, source: Source::TEA, value: 2.0, duration: 1800.0 };

#[test]
fn a_second_tea_of_a_type_replaces_the_first() {
    let mut m = PlayerModifiers::default();
    m.add_defs(&[WOODTEA], 1.0, 1.0, false);
    assert_eq!(m.get_value(Type::WOOD_YIELD, 0.0), 0.5);
    m.add_defs(&[WOODTEA_PURE], 1.0, 1.0, false);
    assert_eq!(m.all.len(), 1);
    assert_eq!(m.get_value(Type::WOOD_YIELD, 0.0), 2.0);
    // AdjustSourceCount only adds: the removal counted too.
    assert_eq!(m.source_count(Source::TEA), 3);
}

#[test]
fn bear_pie_boosts_yields_and_slows_their_clock() {
    let mut m = PlayerModifiers::default();
    m.add_defs(&[WOODTEA], 1.0, 1.0, false);
    let pie = [def(Type::DIGESTION_BOOST, Source::TEA, 1.5, 900.0), def(Type::DIGESTION_BOOST_TIME_MOD, Source::TEA, 2.0, 900.0)];
    m.add_defs(&pie, 1.0, 1.0, false);
    assert_eq!(m.get_value(Type::WOOD_YIELD, 0.0), 0.75);
    let net = save::save_of(&m, false);
    let wood = net.modifiers.iter().find(|x| x.r#type == Type::WOOD_YIELD).unwrap();
    assert_eq!((wood.value, wood.duration, wood.time_remaining), (0.75, 900.0, 900.0));
    let disk = save::save_of(&m, true);
    assert_eq!(disk.modifiers[0].value, 0.5);
    tick::tick_modifiers(&mut m, 10.0);
    let wood = m.all.iter().find(|x| x.kind == Type::WOOD_YIELD).unwrap();
    assert_eq!(wood.time_remaining, 1780.0);
}

#[test]
fn expiry_keeps_the_total_while_another_of_the_type_is_left() {
    let mut m = PlayerModifiers::default();
    m.add_defs(&[def(Type::WOOD_YIELD, Source::TEA, 0.5, 10.0), def(Type::WOOD_YIELD, Source::DART, 0.25, 100.0)], 1.0, 1.0, false);
    assert_eq!(m.get_value(Type::WOOD_YIELD, 0.0), 0.75);
    tick::tick_modifiers(&mut m, 11.0);
    assert_eq!(m.all.len(), 1);
    assert_eq!(m.get_value(Type::WOOD_YIELD, 0.0), 0.75);
    tick::tick_modifiers(&mut m, 100.0);
    assert!(m.all.is_empty());
    assert_eq!(m.get_value(Type::WOOD_YIELD, 0.0), 0.0);
}

#[test]
fn limits_clamp_and_horse_types_are_skipped() {
    let mut m = PlayerModifiers::default();
    m.add_defs(&[def(Type::MOVE_SPEED, Source::DART, -0.5, 10.0), def(Type::MOVE_SPEED, Source::DART, -0.5, 10.0)], 1.0, 1.0, false);
    assert_eq!(m.get_value(Type::MOVE_SPEED, 0.0), -0.7);
    m.add_defs(&[def(Type::HORSE_GALLOP_SPEED, Source::TEA, 1.0, 10.0)], 1.0, 1.0, false);
    assert!(m.all.iter().all(|x| x.kind != Type::HORSE_GALLOP_SPEED));
    m.add_defs(&[def(Type::RADIATION, Source::DART, 5.0, 10.0)], 1.0, 1.0, true);
    assert!(m.all.iter().all(|x| x.kind != Type::RADIATION), "god refuses darts");
}
