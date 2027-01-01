//! What bigmap's pond does to a beancan grenade, a flare and a fire, each beside one on dry land.
//! Without the install or the map each test passes with a note.

use bevy_ecs::prelude::{Entity, World};

use super::harness::Harness;
use super::livestock_live::{FRAME, spawn, world_with};
use crate::entity::Transform;
use crate::weapons::explosive::{Explosive, has_flag, server_init};
use crate::weapons::fireball;
use crate::weapons::flight::Body;
use crate::weapons::world_object::flags::ON;

const BEANCAN: &str = "assets/prefabs/weapons/beancan grenade/grenade.beancan.deployed.prefab";
const FLARE: &str = "assets/prefabs/tools/flareold/flare.deployed.prefab";
const MOLOTOV_FIRE: &str = "assets/bundled/prefabs/fireball_small_molotov.prefab";
const ROWBOAT: &str = "assets/content/vehicles/boats/rowboat/rowboat.prefab";
const POND: (f32, f32) = (-92.0, -552.0);
const LAND: (f32, f32) = (-613.0, -190.0);

fn run(h: &mut Harness, seconds: f32) {
    for _ in 0..(seconds / FRAME.as_secs_f32()).ceil() as usize {
        h.advance(FRAME);
    }
}

fn world() -> Option<Harness> {
    let mut h = world_with(|_| ())?;
    let w = h.sim.world_mut();
    let bodies = crate::combat::data::from_config(w.resource::<crate::ServerConfig>(), w.resource::<crate::truth::StringPool>()).unwrap();
    w.insert_resource(bodies);
    Some(h)
}

/// Lies still: without ground colliders it would fall out of the world.
fn lit(w: &mut World, path: &str, at: (f32, f32)) -> Entity {
    let e = spawn(w, path, at);
    let body = Body { moving: false, ..Body::new(w, e, rsf_physics::Vec3::ZERO) };
    w.entity_mut(e).insert((Explosive::new(None), body));
    server_init(w, e);
    e
}

#[test]
fn a_beancan_goes_out_in_water() {
    let Some(mut h) = world() else { return };
    let [wet, dry] = [POND, LAND].map(|at| lit(h.sim.world_mut(), BEANCAN, at));
    run(&mut h, 1.0);
    let w = h.sim.world();
    assert!(has_flag(w, dry, ON) && w.get::<Explosive>(dry).unwrap().explode_at.is_some(), "burning on land");
    let x = w.get::<Explosive>(wet).unwrap();
    assert!(!has_flag(w, wet, ON) && x.explode_at.is_none() && x.kill_at.is_some(), "a dud in the pond: {x:?}");
    // the longest fuse: 4 s, tripled
    run(&mut h, 13.0);
    assert!(h.sim.world().get_entity(wet).is_ok(), "the dud lies there");
}

#[test]
fn a_flare_ends_in_water() {
    let Some(mut h) = world() else { return };
    let [wet, dry] = [POND, LAND].map(|at| lit(h.sim.world_mut(), FLARE, at));
    run(&mut h, 1.0);
    let w = h.sim.world();
    assert!(w.get_entity(dry).is_ok(), "burns on land");
    assert!(w.get_entity(wet).is_err(), "gone in the pond");
}

#[test]
fn a_fire_goes_out_under_water() {
    let Some(mut h) = world() else { return };
    let w = h.sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(MOLOTOV_FIRE).unwrap();
    let [wet, dry] = [POND, LAND].map(|at| {
        let parent = spawn(w, ROWBOAT, at);
        w.get_mut::<Transform>(parent).unwrap().position.y += 0.6;
        fireball::spawn_on(w, prefab, parent).unwrap()
    });
    run(&mut h, 3.0);
    let w = h.sim.world();
    assert!(w.get_entity(dry).is_ok(), "burns on land");
    assert!(w.get_entity(wet).is_err(), "out in the pond");
}
