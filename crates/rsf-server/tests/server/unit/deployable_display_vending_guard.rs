use bevy_ecs::prelude::*;
use rsf_server::deployable::display::vending::Vending;
use rsf_server::deployable::display::vending_guard::*;

use crate::entity::Transform;
use crate::math::Vec3;

/// A player machine facing +z at the origin, a player behind it (z −1) and one in front (z +1).
fn world() -> (World, Entity, Entity, Entity) {
    let mut w = World::new();
    let at = |z| Transform { position: Vec3::new(0.0, 0.0, z), rotation: Vec3::ZERO };
    let m = rsf_deploy::vending::Machine::default();
    let vm = w.spawn((Vending { m, name_last_edited_by: 0, last_hour_check: 0.0, next_order_refresh: 0.0 }, at(0.0))).id();
    let (behind, front) = (w.spawn(at(-1.0)).id(), w.spawn(at(1.0)).id());
    (w, vm, behind, front)
}

#[test]
fn only_an_admin_behind_the_machine_puts_items_in() {
    let (mut w, vm, behind, front) = world();
    assert!(can_accept_item(&mut w, vm, behind));
    assert!(!can_accept_item(&mut w, vm, front));
}

#[test]
fn a_player_with_the_customer_panel_open_puts_nothing_in_even_from_behind() {
    let (mut w, vm, behind, _) = world();
    add_purchasing(&mut w, vm, behind);
    assert!(!can_accept_item(&mut w, vm, behind));
}

#[test]
fn an_admin_takes_items_out_and_anything_else_is_no_vending_machine() {
    let (mut w, vm, behind, front) = world();
    assert!(can_move_from(&mut w, vm, behind));
    assert!(can_accept_item(&mut w, front, behind), "not a vending machine");
    assert!(can_move_from(&mut w, front, front), "not a vending machine");
}
