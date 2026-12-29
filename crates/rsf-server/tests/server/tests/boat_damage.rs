//! A finished boat hit: its parts pass the damage to it, it is not edited for a while, it dies and becomes a wreck.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::boat_aboard::make_admin;
use super::boat_drive::{Finished, finished};
use super::boat_edit::{edit, stand};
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

/// `playerboat.sink` typed by the player `up` above the hull's deck.
fn sink(b: &mut Builder, hull: Entity, up: f32) {
    stand(b, hull, rsf_physics::v3(0.0, up, 0.0));
    b.h.send(1, rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S("playerboat.sink 0 5".into())).unwrap());
}

/// PlayerBoat.cs:1529-1548: `Vis.Components<ConstructionSkin>` within 5 m of the caller.
#[test]
fn an_admin_sinks_the_boat_it_is_near() {
    super::harness::steam_clients();
    let Finished { mut b, boat, hull, .. } = finished();
    sink(&mut b, hull, 1.0);
    assert!(!ctx::has(b.h.sim.world(), boat, BROKEN), "not an admin");

    make_admin(&mut b);
    sink(&mut b, hull, 6.0);
    assert!(!ctx::has(b.h.sim.world(), boat, BROKEN), "too far up");
    sink(&mut b, hull, 1.0);
    let w = b.h.sim.world();
    assert!(ctx::has(w, boat, BROKEN), "dead at once");
    assert_eq!(get_health(w, boat), 0.0);
}

/// hull.triangle.wood.prefab has its collider on a child of the skin: no `ConstructionSkin` beside it.
#[test]
fn a_skin_with_its_collider_on_a_child_is_not_found() {
    super::harness::steam_clients();
    let Finished { mut b, boat, hull, .. } = finished();
    make_admin(&mut b);
    let w = b.h.sim.world_mut();
    let skin = crate::building::skin::models(w, hull).unwrap()[0].0;
    let mut parts = w.resource::<crate::physics::Physics>().library.prefab(skin).unwrap().to_vec();
    let at = rsf_physics::library::Trs { position: rsf_physics::Vec3::ZERO, rotation: rsf_physics::Quat::IDENTITY, scale: rsf_physics::Vec3::ONE };
    parts.iter_mut().for_each(|p| p.chain = vec![at]);
    let mut library = rsf_physics::library::ColliderLibrary::default();
    library.insert_prefab(skin, parts);
    w.resource_mut::<crate::physics::Physics>().library = std::sync::Arc::new(library);
    sink(&mut b, hull, 1.0);
    assert!(!ctx::has(b.h.sim.world(), boat, BROKEN));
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
