//! A shunt that ends before its wagon has arrived: the tower's buttons are free again.

use bevy_ecs::prelude::Entity;

use super::coaling_tower::{press, tower_at};
use super::train_couple::wagon_of;
use super::train_drive::in_cab;
use crate::base::flags::RESERVED3;
use crate::deployable::ctx;

const ORE: &str = "assets/content/vehicles/trains/wagons/trainwagonunloadable.entity.prefab";
const STEP: std::time::Duration = std::time::Duration::from_millis(50);

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_wagon_destroyed_on_its_way_frees_the_towers_buttons() {
    let mut d = in_cab(false, 30, 5.0, true);
    let wagon = wagon_of(&mut d, ORE, 40.0, true);
    let tower = tower_at(&mut d, wagon, 6.0);
    for _ in 0..20 {
        d.h.advance(STEP);
    }
    press(&mut d, tower, "RPC_Next");
    for _ in 0..10 {
        d.h.advance(STEP);
    }
    let moving = |w: &bevy_ecs::prelude::World, e: Entity| ctx::has(w, e, RESERVED3);
    assert!(moving(d.h.sim.world(), tower), "the wagon isn't drawn on");
    crate::entity::kill::kill(d.h.sim.world_mut(), wagon);
    assert!(!moving(d.h.sim.world(), tower), "the tower still moves a wagon that is gone");
}
