//! Modules put on a car after its spawn (a lift edit, a rolled preset) are part of its body: their colliders,
//! sockets and conditionals follow it when it moves (`entity::child_colliders::adopt`).

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::{Quat, QueryFilter, Vec3 as PVec3, v3};
use serde_json::json;

use super::car_lift_car::{AT, CAR, Rig, TRUNK, TRUNK_ITEM, id, spawn};
use super::car_lift_rpcs::{chassis, give, move_item, send};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::physics::game_overloads_port::line_of_sight;
use crate::truth::Prefabs;
use crate::truth::modular_car::parse;
use crate::truth::scriptables::Scriptables;
use crate::vehicle::attached_modules::attached;
use crate::vehicle::conditionals::body_data::{BodyCollider, BodyPrefab, BodyShape};
use crate::vehicle::{car_body_live, car_sync};
use crate::vehicle::conditionals::data::{Conditional, ModuleData, SocketSettings};
use crate::vehicle::conditionals::ModuleConditionals;
use crate::vehicle::modular_car::PresetModules;

const LAYER: u8 = 13;
const MASK: i32 = 1 << LAYER;
const SOCKETS: [PVec3; 2] = [v3(0.0, 0.0, 1.0), v3(0.0, 0.0, -1.0)];
/// A trunk's collider that stands on a front socket only.
const FRONT_ONLY: PVec3 = v3(3.0, 0.0, 0.0);
/// The car after its move: 40 m on, turned a quarter.
const TO: Vec3 = Vec3::new(40.0, 32.0, 5.0);

fn part(center: PVec3) -> Part {
    Part { layer: LAYER, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Box { center, size: v3(0.8, 0.8, 0.8) } }
}

/// `chassis` with a front and a back socket and a trunk that has colliders.
fn rig() -> Rig {
    let mut r = chassis();
    let w = r.w();
    let mut library = ColliderLibrary::default();
    library.insert_prefab(CAR, vec![part(PVec3::ZERO)]);
    library.insert_prefab(TRUNK, vec![part(PVec3::ZERO), part(FRONT_ONLY)]);
    w.resource_mut::<Physics>().library = Arc::new(library);
    let mut data = w.resource_mut::<ModuleData>();
    for (socket, location) in data.chassis.get_mut(&CAR).unwrap().iter_mut().zip([1, 2]) {
        socket.location = location;
    }
    let front = SocketSettings { on_location: true, location: 1, on_wheel: false, wheel: 0 };
    data.modules.get_mut(&TRUNK).unwrap().conditionals = vec![Conditional {
        on_health: false,
        health: (0.0, 1.0),
        on_adjacent: false,
        adjacent: 0,
        matching: 0,
        on_lockable: false,
        lockable: false,
        sockets: vec![front],
        colliders: vec![FRONT_ONLY],
        seat_config: None,
        path: None,
    }];
    r
}

fn at(from: Vec3, yaw: Quat, local: PVec3) -> PVec3 {
    PVec3::from(from) + yaw.rotate(local)
}

/// What a shot straight down on `p` hits.
fn shot(w: &World, p: PVec3) -> Option<u64> {
    let hit = w.resource::<Physics>().world.raycast(p + v3(0.0, 2.0, 0.0), v3(0.0, -1.0, 0.0), 2.0, &QueryFilter::mask(MASK));
    hit.map(|h| h.owner)
}

/// Whether a shot, a look across and a body at `p` all meet module `m`, or (`None`) nothing.
fn stands(w: &World, p: PVec3, m: Option<Entity>) {
    assert_eq!(shot(w, p), m.map(|m| id(w, m)), "shot at {p:?}");
    let side = v3(0.0, 0.3, 0.0);
    // along the diagonal: past the neighbours
    let across = v3(0.6, 0.0, 0.6);
    assert_eq!(line_of_sight(w, p + side - across, p + side + across, MASK, None), m.is_none(), "sight at {p:?}");
    assert_eq!(w.resource::<Physics>().world.check_sphere(p, 0.2, &QueryFilter::mask(MASK)), m.is_some(), "body at {p:?}");
}

fn on_the_car(w: &World, car: Entity, from: Vec3, yaw: Quat) {
    let modules = attached(w, car);
    assert_eq!(modules.len(), 2);
    for (i, &m) in modules.iter().enumerate() {
        let p = at(from, yaw, SOCKETS[i]);
        stands(w, p, Some(m));
        let t: PVec3 = w.get::<Transform>(m).unwrap().position.into();
        assert!((t - p).length_squared() < 1e-6, "module {i} is at {t:?}, not {p:?}");
    }
}

fn drive_away(w: &mut World, car: Entity) {
    // tilted, on a raised lift
    let (from, tilt) = (w.get::<Transform>(car).unwrap().position, crate::entity::bounds::rotation_of(w, car));
    on_the_car(w, car, from, tilt);
    let mut t = w.get_mut::<Transform>(car).unwrap();
    (t.position, t.rotation) = (TO, Vec3::new(0.0, 90.0, 0.0));
    crate::entity::colliders::move_colliders(w, car);
    for s in SOCKETS {
        stands(w, at(from, tilt, s), None);
        stands(w, at(from, tilt, s + FRONT_ONLY), None);
    }
    let turned = crate::entity::bounds::rotation_of(w, car);
    on_the_car(w, car, TO, turned);
    for (i, m) in attached(w, car).into_iter().enumerate() {
        assert_eq!(w.get::<ModuleConditionals>(m), Some(&ModuleConditionals { first_socket: i, active: vec![i == 0] }));
        stands(w, at(TO, turned, SOCKETS[i] + FRONT_ONLY), (i == 0).then_some(m));
    }
}

#[test]
fn modules_put_on_at_the_lift_move_with_the_car() {
    let mut r = rig();
    send(&mut r, "RPC_OpenEditing");
    for _ in 0..2 {
        let uid = give(&mut r, TRUNK_ITEM, 1);
        move_item(&mut r, uid, 0, -1);
    }
    let car = r.car;
    drive_away(r.w(), car);
}

/// The car's move assigns no module's local pose: its Rigidbody keeps every shape bit for bit, else PhysX makes the
/// actor again each step.
#[test]
fn a_moving_car_keeps_its_modules_shapes() {
    let mut r = rig();
    let car = r.car;
    let w = r.w();
    let collider = BodyCollider {
        path: "Box".into(),
        enabled: true,
        active: true,
        trigger: false,
        layer: LAYER,
        levels: Vec::new(),
        shape: BodyShape::Box { center: v3(0.3, 0.7, 0.1), size: v3(0.8, 0.8, 0.8) },
        wheel: None,
    };
    let mut data = w.resource_mut::<ModuleData>();
    for (prefab, rigidbody_mass) in [(CAR, Some(1000.0)), (TRUNK, None)] {
        data.bodies.insert(prefab, BodyPrefab { colliders: vec![collider.clone()], rigidbody_mass, mass: None, centre_of_mass: None });
    }
    car_body_live::create(w, car);
    send(&mut r, "RPC_OpenEditing");
    for _ in 0..2 {
        let uid = give(&mut r, TRUNK_ITEM, 1);
        move_item(&mut r, uid, 0, -1);
    }
    let w = r.w();
    let shapes = |w: &World| car_sync::synced(w, car).unwrap().unwrap().shapes;
    car_sync::sync(w, car).unwrap();
    let before = shapes(w);
    assert_eq!(before.len(), 3, "the chassis' box and one per trunk");
    for i in 0..12u8 {
        let turn = f32::from(i) * 29.0;
        let mut t = w.get_mut::<Transform>(car).unwrap();
        (t.position, t.rotation) = (Vec3::new(TO.x + turn, TO.y, TO.z), Vec3::new(3.0 + turn / 40.0, turn, 5.0));
        crate::entity::colliders::move_colliders(w, car);
        assert_eq!(shapes(w), before, "turned {turn}");
    }
}

#[test]
fn a_rolled_presets_modules_move_with_the_car() {
    let mut r = rig();
    let w = r.w();
    let settings = json!({"spawnSettings": {"useSpawnSettings": true, "minStartHealthPercent": 0.5, "maxStartHealthPercent": 0.5,
        "adminBonus": "None", "configurationOptions": ["ModularCarPresetConfig:Trunks"]}});
    let trunk = "ItemModVehicleModule:trunk.item";
    let presets = json!({"ModularCarPresetConfig:Trunks": {"socketItemDefs": [trunk, trunk, null, null]}});
    let mut prefabs = w.resource_mut::<Prefabs>();
    prefabs.scriptables = Scriptables::from_json(&presets.to_string()).unwrap().into();
    prefabs.get_mut(CAR).unwrap().fields.base.modular.as_mut().unwrap().spawn = parse(&settings, &["BaseModularVehicle".into()]).unwrap().spawn;
    let car = spawn(w, CAR, Vec3::new(AT.x - 30.0, AT.y, AT.z), None);
    if w.get::<PresetModules>(car).is_some() {
        crate::vehicle::modular_preset::spawn_modules(w, car);
    }
    assert!(w.get::<Networkable>(car).is_some());
    drive_away(w, car);
}
