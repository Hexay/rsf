//! An armoured window slides after `BaseVehicleModule.RPC_Use`: shots pass where it stood, and the car's body follows.

use std::sync::Arc;

use rsf_physics::library::{ColliderLibrary, Part, PartShape, Trs};
use rsf_physics::{Quat, QueryFilter, Vec3 as PVec3, v3};

use super::*;
use crate::base::flags::RESERVED3;
use crate::physics::Physics;
use crate::vehicle::conditionals::body_data::{BodyCollider, BodyPrefab, BodyShape};
use crate::vehicle::conditionals::data::ModuleData;
use crate::vehicle::engine::Engine;
use crate::vehicle::sliding_windows::SlidingWindows;

const USE: &str = "BaseVehicleModule.RPC_Use";
const PATH: &str = "Side/Window_R_COL";
const LAYER: u8 = 13;
const SIZE: PVec3 = v3(0.1, 0.2, 0.4);

/// The window's levels: 1.2 m right and 2 m up, its own a little off the closed position as in the prefab.
fn levels() -> Vec<Trs> {
    let at = |position| Trs { position, rotation: Quat::IDENTITY, scale: PVec3::ONE };
    vec![at(v3(1.2, 2.0, 0.0)), at(v3(0.0, -0.05, 0.0))]
}

fn armoured() -> Car {
    let mut c = Car::locked_in(|w| {
        let hex = |v: f32| format!("{:08x}", v.to_bits());
        let part = json!({"path": PATH, "closed": [hex(0.0), hex(0.0), hex(0.0)], "open": [hex(0.0), hex(0.5), hex(0.0)]});
        let slider = json!({"collider": "Window_R_COL", "flag": RESERVED3, "moveTime": hex(0.5), "parts": [{"path": null}, part]});
        let mut data = ModuleData::from_json(&json!({"modules": {"cockpit": {"sliding": [slider]}}}), |_| Some(COCKPIT));
        let window = BodyCollider {
            path: PATH.into(),
            enabled: true,
            active: true,
            trigger: false,
            layer: LAYER,
            levels: levels(),
            shape: BodyShape::Box { center: PVec3::ZERO, size: SIZE },
            wheel: None,
        };
        let body = |colliders, rigidbody_mass| BodyPrefab { colliders, rigidbody_mass, mass: None, centre_of_mass: None };
        let chassis = BodyCollider { path: "Chassis".into(), levels: Vec::new(), ..window.clone() };
        data.bodies.insert(CAR, body(vec![chassis], Some(1000.0)));
        data.bodies.insert(COCKPIT, body(vec![window], None));
        w.insert_resource(data);
        let mut library = ColliderLibrary::default();
        library.insert_prefab(COCKPIT, vec![Part { layer: LAYER, exclude_layers: 0, chain: levels(), shape: PartShape::Box { center: PVec3::ZERO, size: SIZE } }]);
        w.insert_resource(Physics { library: Arc::new(library), ..Physics::empty() });
    });
    // as the lift does for a module it puts on
    let cockpit = c.cockpit;
    crate::entity::child_colliders::adopt(c.world(), cockpit);
    c
}

/// Whether a shot through the side `y` above the window's parent meets the cockpit.
fn hit(c: &mut Car, y: f32) -> bool {
    let cockpit = c.cockpit;
    let (at, turn) = crate::entity::child_colliders::pose(c.world(), cockpit);
    let from = at + turn.rotate(v3(3.0, 2.0 + y, 0.0));
    c.world().resource::<Physics>().world.raycast(from, turn.rotate(v3(-1.0, 0.0, 0.0)), 3.0, &QueryFilter::mask(1 << LAYER)).is_some()
}

/// The height of the window's shape on the car's body, from its parent.
fn shape_height(c: &mut Car) -> f32 {
    let car = c.car;
    let body = &c.world().get::<Engine>(car).expect("a car has an engine model").0.car.body;
    assert_eq!(body.shapes.len(), 2, "the chassis and the window");
    f32::from_bits(body.shapes[1][7]) - 2.0
}

fn percent(c: &mut Car) -> Option<f32> {
    let cockpit = c.cockpit;
    c.world().get::<SlidingWindows>(cockpit).expect("the cockpit has a window").0[0]
}

#[test]
fn a_shot_passes_the_open_window_and_meets_the_closed_one() {
    let mut c = armoured();
    let (car, me, seat, cockpit) = (c.car, c.me, c.seat, c.cockpit);
    assert_eq!(percent(&mut c), None);
    assert!(hit(&mut c, -0.1) && !hit(&mut c, 0.12), "as in the prefab");
    assert!(lock::try_add_player(c.world(), car, 7));
    crate::vehicle::mount::mount_player(c.world(), me, seat, NEAR);

    c.send(cockpit, USE, Some("Window_R_COL"));
    let half = percent(&mut c).expect("it moves");
    assert!(half > 0.0 && half < 1.0, "200 ms into a 0.5 s slide: {half}");
    assert!(hit(&mut c, half * 0.5) && !hit(&mut c, half * 0.5 - 0.15), "on its way");
    c.h.advance(Duration::from_secs(1));
    assert_eq!(percent(&mut c), Some(1.0));
    assert!(!hit(&mut c, 0.0) && hit(&mut c, 0.5), "open");
    assert!((shape_height(&mut c) - 0.5).abs() < 1e-3);

    c.send(cockpit, USE, Some("Window_R_COL"));
    c.h.advance(Duration::from_secs(1));
    assert_eq!(percent(&mut c), Some(0.0));
    assert!(hit(&mut c, 0.09) && !hit(&mut c, 0.5), "closed: at its closed position, not the prefab's");
    assert!(shape_height(&mut c).abs() < 1e-3);
}
