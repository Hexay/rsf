//! A player boat under full power runs into a floating junk pile (`PlayerBoat.ProcessCollision`).

use super::physx_player_boat_drive::built;
use crate::conn::convars::ConsoleVars;
use crate::math::Vec3;

const PILE: &str = "assets/prefabs/misc/junkpile_water/junkpile_water_a.prefab";
/// The least a player boat weighs, this one's 1000 kg; a pile breaks from 2000 on.
const ITS_MASS: (&str, &str) = ("junkpilewater.minimumplayerboatmasstobedestroyed", "1000");

/// Whether the pile 25 m ahead of a boat of two hulls is broken.
fn ram(vars: &[(&str, &str)]) -> bool {
    let mut b = built(2);
    for _ in 0..4 {
        b.with_engine(100);
    }
    let from = b.position(b.boat);
    let w = b.sim.world_mut();
    for (name, value) in vars {
        w.resource_mut::<ConsoleVars>().set(name, value);
    }
    let id = w.resource::<crate::truth::Prefabs>().id_of(PILE).expect(PILE);
    let pile = crate::entity::spawn::create_entity(w, id, Vec3::new(from.x, 0.0, from.z + 25.0), Vec3::ZERO).unwrap();
    let mut fastest = 0.0f32;
    let mut steps = 0;
    while steps < 160 && b.sim.world().get_entity(pile).is_ok() {
        b.run(1);
        fastest = fastest.max(b.speed());
        steps += 1;
    }
    let broken = b.sim.world().get_entity(pile).is_err();
    println!("measured {vars:?}: pile broken {broken} after {steps} steps, {fastest} m/s at most, {} now", b.speed());
    assert!(fastest > 8.0 && (broken || b.speed() < fastest / 2.0), "never met the pile at speed");
    broken
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_heavy_fast_boat_breaks_a_junk_pile() {
    assert!(ram(&[ITS_MASS]), "left whole");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_light_or_slow_boat_leaves_a_junk_pile_whole() {
    assert!(!ram(&[]), "too light");
    assert!(!ram(&[ITS_MASS, ("junkpilewater.minimumplayerboatvelocitytobedestroyed", "50")]), "too slow");
    assert!(!ram(&[ITS_MASS, ("junkpilewater.destroyablebyplayerboats", "false")]), "switched off");
}
