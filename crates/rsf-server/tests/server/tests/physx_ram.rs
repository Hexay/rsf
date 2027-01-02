//! A fresh battering ram and its door in the PhysX scene against a spawned vanilla one (tap CarShapesTap, ramland-6, ram 4665).

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physx::joints::Raw;

use crate::item_physics::physx::Scene;
use crate::math::Vec3;
use crate::vehicle::engine::Engine;

const RAM: &str = "assets/content/vehicles/siegeweapons/batteringram/batteringram.entity.prefab";

/// Unrotated, 3.3 m above the ground it lands on.
const SPAWN: [u32; 7] = [0x4150_0000, 0x418f_f921, 0xc2f6_0000, 0, 0, 0, 0x3f80_0000];

/// The ram's and its door's global pose (q, p) before each fixed step: at rest, falling, then on the ground.
const FALL: [[[u32; 7]; 2]; 6] = [
    [
        [0xb36c_0000, 0xb38e_0000, 0x3432_0000, 0x3f80_0082, 0x414f_ff0e, 0x418f_f922, 0xc2f6_0035],
        [0x3f35_04f4, 0, 0, 0x3f35_04f4, 0x4150_0000, 0x4199_d651, 0xc2fc_f021],
    ],
    [
        [0xb36c_0000, 0xb39e_0000, 0x342e_0000, 0x3f80_0000, 0x414f_ff0a, 0x418f_abfb, 0xc2f6_0034],
        [0x3f35_04f4, 0x3387_f947, 0x3430_c058, 0x3f35_04f4, 0x414f_ff17, 0x4199_894d, 0xc2fc_f06f],
    ],
    [
        [0xb36c_0000, 0xb39e_0000, 0x342e_0000, 0x3f80_0000, 0x414f_ff0a, 0x418f_12ae, 0xc2f6_0034],
        [0x3f35_01d7, 0x336f_ed36, 0x3431_80a5, 0x3f35_0811, 0x414f_ff0a, 0x4198_efde, 0xc2fc_f055],
    ],
    [
        [0xb36c_0000, 0xb39e_0000, 0x342e_0000, 0x3f80_0000, 0x414f_ff0a, 0x418e_2e85, 0xc2f6_0034],
        [0x3f35_014c, 0x336f_e584, 0x3431_804b, 0x3f35_089a, 0x414f_ff0a, 0x4198_0bb6, 0xc2fc_f055],
    ],
    [
        [0xb36c_0000, 0xb39e_0000, 0x342e_0000, 0x3f80_0000, 0x414f_ff0a, 0x418d_00ac, 0xc2f6_0034],
        [0x3f35_005d, 0x336f_d9db, 0x3431_7ffe, 0x3f35_0989, 0x414f_ff0a, 0x4196_dddc, 0xc2fc_f055],
    ],
    [
        [0x3c3d_97aa, 0xba5c_d330, 0xbc8a_42c6, 0x3f7f_f242, 0x414f_8ecf, 0x418c_66a9, 0xc2f6_0a04],
        [0x3f34_e0cf, 0xbc4d_469d, 0xbc39_cba9, 0x3f35_1bd7, 0x4150_5129, 0x4196_e7fd, 0xc2fc_ebaa],
    ],
];

fn ram_at_spawn(w: &mut World) -> Entity {
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(RAM).unwrap();
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO).unwrap();
    super::physx_crane::place(w, e, SPAWN);
    crate::vehicle::car_body_live::create(w, e);
    e
}

fn poses(w: &World, e: Entity) -> [[u32; 7]; 2] {
    let s = w.non_send::<Scene>();
    let c = s.cars.iter().find(|c| c.e == e).expect("not in the scene");
    [c.id, c.door.as_ref().expect("no door").id].map(|id| {
        let st = s.world.state(id);
        [st.q[0], st.q[1], st.q[2], st.q[3], st.p[0], st.p[1], st.p[2]].map(f32::to_bits)
    })
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_ram_starts_where_its_mass_rounds_leave_it() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let e = ram_at_spawn(w);
    let body = &w.get::<Engine>(e).unwrap().0.car.body;
    let i = body.inertia();
    assert_eq!(body.shapes.len(), 71);
    // the roof's two scaled convex meshes: pose q p, then the mesh scale
    for (i, vanilla) in [
        (44, [0x3f31_b334, 0x3dd1_161e, 0x3dd4_5a12, 0x3f34_7979, 0x3fa9_52d0, 0x4062_2a68, 0x4029_eb80, 1, 0x3e2d_8c19, 0x3e24_2853, 0x3e8d_11f8]),
        (45, [0x3f31_b334, 0x3dd1_161e, 0x3dd4_5a12, 0x3f34_7979, 0x3faa_1768, 0x4060_f318, 0x3fac_49c0, 1, 0x3e2d_8c19, 0x3e24_2853, 0x3e8d_11f8]),
    ] {
        assert_eq!(body.shapes[i][2..13], vanilla, "shape {i}: {:08x?}", &body.shapes[i][2..13]);
    }
    assert_eq!([i.x, i.y, i.z].map(f32::to_bits), [0x473d_21ac, 0x4727_d6fa, 0x46f5_ec3c]);
    crate::item_physics::physx::cars_before_fixed_update(w);
    let got = poses(w, e);
    assert_eq!(got, FALL[0], "{got:08x?}");
}

/// The door's tensor, centre of mass and hinge once its first mass round ran: the tap's `it`, `cmass`, `jobj` (both
/// joint frames) and `joint d6` (c2b).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rams_door_has_vanillas_mass_and_hinge() {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let e = ram_at_spawn(w);
    crate::item_physics::physx::cars_before_fixed_update(w);
    let s = w.non_send::<Scene>();
    let c = s.cars.iter().find(|c| c.e == e).expect("not in the scene");
    let door = c.door.as_ref().expect("no door");
    let m = s.world.mass_frame(door.id);
    assert_eq!(m.inertia.map(f32::to_bits), [0x41df_a155, 0x42ad_d9a2, 0x426d_fe7e]);
    assert_eq!(m.com_pose.map(f32::to_bits), [0, 0xbd2f_7800, 0xbf7a_c4d0, 0xb4e4_af03, 0, 0, 0x3f80_0000]);
    let object = door.joint.raw(Raw::Object, 48);
    let frames = [0x3f80_0000, 0, 0, 0, 0, 0x3080_0000, 0x3c23_d801, 0xbf35_04f3, 0x8000_0000, 0, 0x3f35_04f3, 0, 0x3f9c_8b50, 0xc05e_0420];
    assert!(object.windows(14).any(|w| w == frames), "{object:08x?}");
    let c2b = &door.joint.raw(Raw::Data, 18)[4..];
    let vanilla = [
        0x3f80_0000, 0, 0, 0xb4e4_af03, 0, 0x3d2f_771e, 0x3f7d_5431, 0xbf0e_7fb6, 0xbdbe_7bc6, 0xbc5f_8c44, 0x3f53_4ec4, 0x3ec4_ed31, 0x3fd5_a4af,
        0xc042_9974,
    ];
    assert_eq!(c2b, vanilla, "{c2b:08x?}");
}

/// The door's rounds of out/botfarm/accept-silent-v2: on the ground 0.65 to 0.81 s after the command, at 314.8°, and back
/// after 1.08 to 1.19 s. This ram stands on other ground, so its angle and times are only near those.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rams_door_falls_open_and_is_drawn_shut_again_and_again() {
    use crate::vehicle::ram_door;
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = true;
        c.determ.lockstep = 0.031_25;
    });
    let e = ram_at_spawn(sim.world_mut());
    let mut steps = 0;
    let mut run = |sim: &mut crate::sim::Sim, done: &dyn Fn(&World) -> bool| {
        // 4 s as in the recording: a ram left for 10 s sleeps, and its door is done after 3 s still instead
        (1..=64).find(|_| {
            steps += 1;
            sim.step(Duration::from_micros(62_500) * steps, Vec::new());
            done(sim.world())
        })
    };
    run(&mut sim, &|_| false);
    let angle = |w: &World| crate::vehicle::ram_px::wheel_and_door(w, e).expect("the scene has not moved it").1;
    for round in 0..3 {
        ram_door::open(sim.world_mut(), e);
        let fell = run(&mut sim, &|w| !ram_door::busy(w, e)).expect("never on the ground");
        assert!((8..=16).contains(&fell), "round {round}: open after {fell} steps");
        run(&mut sim, &|_| false);
        let lies = angle(sim.world());
        assert!((305.0..330.0).contains(&lies), "round {round}: lies at {lies}");
        ram_door::close(sim.world_mut(), e);
        let shut = run(&mut sim, &|w| !ram_door::busy(w, e)).expect("never back in its frame");
        assert!((14..=22).contains(&shut), "round {round}: shut after {shut} steps");
        assert!((angle(sim.world()) - 90.0).abs() <= 1.0);
    }
}

/// A joint broken by a step: no door to open any more, and its gib lies there (`SpawnDoorGib`).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_door_torn_off_its_hinge_becomes_a_gib() {
    use crate::base::flags::{RESERVED14, RESERVED15, has};
    use crate::vehicle::ram_door;
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = true;
        c.determ.lockstep = 0.031_25;
    });
    let e = ram_at_spawn(sim.world_mut());
    let gibs = |w: &mut World| {
        let all: Vec<Entity> = w.query::<(Entity, &crate::entity::Networkable)>().iter(w).map(|(e, _)| e).collect();
        all.into_iter().filter(|&g| crate::deployable::ctx::is(w, g, "ServerGib")).count()
    };
    for i in 1..=80 {
        if i == 64 {
            ram_door::open(sim.world_mut(), e);
            crate::item_physics::physx::cars::with_car(sim.world_mut(), e, |_, c| {
                c.door.as_mut().expect("no door").joint.set_break(1.0, 1.0);
            });
        }
        assert_eq!(gibs(sim.world_mut()), usize::from(has(sim.world(), e, RESERVED15)), "step {i}");
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
    }
    let w = sim.world();
    assert!(has(w, e, RESERVED15) && !has(w, e, RESERVED14));
    assert!(!ram_door::can_open(w, e) && !ram_door::can_close(w, e));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_ram_falls_with_its_door_as_vanillas() {
    // the recording's clock started at 0: no handbrake in its first 2 s
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = true;
        c.determ.lockstep = 0.031_25;
    });
    let e = ram_at_spawn(sim.world_mut());
    crate::item_physics::physx::cars_before_fixed_update(sim.world_mut());
    let mut got = vec![poses(sim.world(), e)];
    for i in 1..40 {
        sim.step(Duration::from_micros(62_500) * i, Vec::new());
        let now = poses(sim.world(), e);
        if got.last() != Some(&now) {
            got.push(now);
        }
    }
    // TODO(exact): step 6, the first after touching the ground, parts from vanilla's
    for (step, (ours, vanilla)) in got.iter().zip(&FALL).enumerate() {
        assert_eq!(ours, vanilla, "step {step}: {ours:08x?}");
    }
    let (_, door) = crate::vehicle::ram_px::wheel_and_door(sim.world(), e).expect("the scene has not moved it");
    assert!(door != 90.0, "the door has not swung");
}
