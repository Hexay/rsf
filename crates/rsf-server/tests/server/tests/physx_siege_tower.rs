//! A siege tower on its side under PhysX: it lies until a player's `SV_RequestRaise`, then stands up as vanilla's does
//! (accept-commands-v2's tower 29183: up.y -0.12 at the command, 0.08, 0.86, 0.99, 1.00 at each CheckIfTipped, 2 s apart).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::car_lock_rpcs::rpc_id;
use super::damage_fixture::player;
use super::harness::Harness;
use super::physx_crane::place;
use crate::base::flags::{self, RESERVED16};
use crate::entity::Networkable;
use crate::math::Vec3;

const TOWER: &str = "assets/content/vehicles/siegeweapons/siegetower/siegetower.entity.prefab";
const STEP: Duration = Duration::from_micros(62_500);

/// Vanilla's pose and size words of some drawbridge shapes in data/repro/siege-bodies.txt: the three `Bone_bridge` and `Bone_cog2`.
const BRIDGES: [&str; 4] = [
    "bf3504f6 00000000 00000000 3f3504f0 bc8c4000 409a2680 4030926c 3f933333 3f800006 3d4cccd7",
    "3f3504f3 00000000 00000000 bf3504f3 bcf90000 412d9580 40329728 3f900000 3f9f498d 3d16872b",
    "bf3504f6 00000000 00000000 3f3504f0 bc8c4000 41013c40 4027198c 3f933333 3f800006 3d4cccd7",
    "bf3504f6 00000000 00000000 3f3504f0 3b960000 40eaddc0 3fc339b8 3cccccd7 3f99999a",
];

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_drawbridges_hang_as_vanillas() {
    let mut h = Harness::from_sim(super::player_water::boot_with(|c| c.physx = true));
    let w = h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(TOWER).unwrap();
    let tower = crate::entity::spawn::create_entity(w, id, Vec3::new(-280.0, 7.0, 456.0), Vec3::ZERO).unwrap();
    place(w, tower, [0xc38c0000, 0x40e00000, 0x43e40000, 0xbf3504f4, 0, 0, 0x3f3504f4]);
    crate::vehicle::car_body_live::create(w, tower);
    let shapes = &w.get::<crate::vehicle::engine::Engine>(tower).unwrap().0.car.body.shapes;
    for words in BRIDGES {
        let vanilla: Vec<u32> = words.split(' ').map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
        // x and y bit for bit; z is 2e-6 off, see `embedded::tower`. Without the SetParent all three are 3e-5 off.
        let z = |w: &[u32]| f32::from_bits(w[6]);
        let same = |s: &[u32]| s[..6] == vanilla[..6] && (z(s) - z(&vanilla)).abs() < 3e-6;
        assert!(shapes.iter().any(|s| s.len() > 8 && same(&s[2..])), "{words}");
    }
}

fn up(w: &World, e: Entity) -> f32 {
    crate::entity::bounds::world_frame(w, e).1.rotate(rsf_physics::Vec3::UP).y
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_tower_on_its_side_stands_up_when_told() {
    let mut h = Harness::from_sim(super::player_water::boot_with(|c| c.physx = true));
    let run = |h: &mut Harness, seconds: u32| (0..16 * seconds).for_each(|_| drop(h.advance(STEP)));
    h.join(1, 7);
    let me = player(&h, 1);
    let w = h.sim.world_mut();
    // a live server's invokes run by method name (`entity::invoke_actions`)
    w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
    let id = w.resource::<crate::truth::Prefabs>().id_of(TOWER).unwrap();
    let tower = crate::entity::spawn::create_entity(w, id, Vec3::new(13.0, 21.0, -123.0), Vec3::ZERO).unwrap();
    // the recording's spawn: 90 degrees about x
    let half = std::f32::consts::FRAC_1_SQRT_2;
    place(w, tower, [13.0, 21.0, -123.0, -half, 0.0, 0.0, half].map(f32::to_bits));
    crate::vehicle::car_body_live::create(w, tower);
    run(&mut h, 14);
    let lying = up(h.sim.world(), tower);
    assert!(lying < 0.175 && flags::has(h.sim.world(), tower, RESERVED16), "it lies: up.y {lying}");

    let at = crate::entity::bounds::position(h.sim.world(), tower).unwrap();
    crate::entity::antihack::teleport(h.sim.world_mut(), me, Vec3::new(at.x + 1.0, at.y + 1.0, at.z));
    let (entity, name_id) = (h.sim.world().get::<Networkable>(tower).unwrap().id.0, rpc_id("SiegeTower.SV_RequestRaise"));
    let _ = h.send(1, RpcMessage { entity, name_id, args: Vec::new() }.encode().unwrap());
    let mut ups = [0.0; 6];
    for u in &mut ups {
        run(&mut h, 2);
        *u = up(h.sim.world(), tower);
    }
    assert!(ups[4] > 0.9 && ups[5] > 0.9, "{lying} then {ups:?}");
    assert!(!flags::has(h.sim.world(), tower, RESERVED16), "it stands");
}
