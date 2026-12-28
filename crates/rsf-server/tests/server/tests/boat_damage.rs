//! A finished boat hit: its parts pass the damage to it, it is not edited for a while, it dies and becomes a wreck.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::boat_drive::{Finished, finished};
use super::boat_edit::edit;
use super::building_harness::Builder;
use crate::base::flags::{BROKEN, ON, RESERVED18};
use crate::combat::health_port::get_health;
use crate::deployable::ctx;
use crate::entity::saved::Restored;

fn hit(b: &mut Builder, part: Entity, amount: f32) {
    let player = b.player();
    crate::combat::hurt_call::hurt_amount(b.h.sim.world_mut(), part, amount, crate::combat::damage::BULLET, Some(player), true);
    b.h.advance(Duration::from_millis(100));
}

fn damage_taken(b: &Builder, block: Entity) -> f32 {
    b.h.sim.world().get::<Restored>(block).unwrap().0.boat_building_block.as_ref().map_or(0.0, |r| r.damage_taken)
}

#[test]
fn a_hit_on_a_finished_boats_part_is_the_boats() {
    let Finished { mut b, station, boat, hull, sail, .. } = finished();
    let w = b.h.sim.world();
    let (whole, planks, cloth) = (get_health(w, boat), get_health(w, hull), get_health(w, sail));
    hit(&mut b, hull, 20.0);
    hit(&mut b, sail, 10.0);
    let w = b.h.sim.world();
    assert_eq!((get_health(w, hull), get_health(w, sail)), (planks, cloth), "the parts keep their health");
    assert_eq!(get_health(w, boat), whole - 30.0);
    // PlayerBoat.cs:1636: a block remembers its share, a deployable does not
    assert_eq!((damage_taken(&b, hull), damage_taken(&b, sail)), (20.0, 0.0));
    edit(&mut b, station);
    assert!(ctx::has(b.h.sim.world(), station, ON), "a boat this young has no damage cooldown");
    hit(&mut b, hull, 5.0);
    assert_eq!(get_health(b.h.sim.world(), hull), planks - 20.0 - 5.0, "a block on its own takes its own hits");
}

#[test]
fn a_boat_hit_a_while_after_its_launch_is_not_edited() {
    let Finished { mut b, station, hull, .. } = finished();
    b.h.advance(Duration::from_secs(31));
    hit(&mut b, hull, 1.0);
    edit(&mut b, station);
    assert!(!ctx::has(b.h.sim.world(), station, ON), "refused for 30 s");
    b.h.advance(Duration::from_secs(25));
    edit(&mut b, station);
    assert!(ctx::has(b.h.sim.world(), station, ON));
}

#[test]
fn a_dead_boat_is_a_wreck_before_it_is_gone() {
    let Finished { mut b, station, boat, hull, sail, .. } = finished();
    hit(&mut b, hull, 1000.0);
    let w = b.h.sim.world();
    assert!(ctx::has(w, boat, BROKEN));
    assert!(!ctx::has(w, boat, RESERVED18));
    assert!(w.get_entity(hull).is_ok() && w.get_entity(sail).is_ok());
    edit(&mut b, station);
    assert!(!ctx::has(b.h.sim.world(), station, ON), "a dying boat is not edited");
    b.h.advance(Duration::from_secs(20));
    assert!(ctx::has(b.h.sim.world(), boat, RESERVED18), "a destructible wreck 20 s on");
    let cloth = get_health(b.h.sim.world(), sail);
    hit(&mut b, sail, 10.0);
    assert_eq!(get_health(b.h.sim.world(), sail), cloth - 10.0, "whose parts take their own hits");
    b.h.advance(Duration::from_secs(1800));
    assert!(b.h.sim.world().get_entity(boat).is_err());
}
