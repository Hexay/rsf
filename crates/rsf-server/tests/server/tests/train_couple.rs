//! A player drives a workcart into a standing wagon: they couple, the wagon goes along, `RPC_WantsUncouple` leaves it behind.

use bevy_ecs::prelude::Entity;
use rsf_vehicle::input::button::BACKWARD;

use super::train_drive::{Driver, aboard, both};
use crate::base::flags::{RESERVED2, RESERVED3};
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::truth::trains::TrainTracks;
use crate::vehicle::engine::train_track::point_and_tangent_world;

const WAGON: &str = "assets/content/vehicles/trains/wagons/trainwagona.entity.prefab";
const LINE: usize = 30;
/// Workcart front coupling 5.549 m ahead of its origin, a wagon's rear one 8.179 m behind.
pub(super) const COUPLED: f32 = 5.549 + 8.179;

fn wagon(d: &mut Driver, dist: f32, along: bool) -> Entity {
    wagon_of(d, WAGON, dist, along)
}

pub(super) fn wagon_of(d: &mut Driver, path: &str, dist: f32, along: bool) -> Entity {
    let w = d.h.sim.world_mut();
    let (at, tangent) = point_and_tangent_world(w.resource::<TrainTracks>(), LINE, dist);
    let facing = if along { tangent } else { -tangent };
    let rot = crate::math::unity::euler_angles(crate::math::unity::look_rotation(facing, rsf_physics::Vec3::UP));
    let prefabs = w.resource::<crate::truth::Prefabs>();
    let prefab = prefabs.id_of(path).expect("a wagon prefab");
    crate::entity::spawn::create_entity(w, prefab, Vec3::new(at.x, at.y, at.z), rot.into()).expect("a wagon")
}

pub(super) fn at(d: &Driver, e: Entity) -> Vec3 {
    d.h.sim.world().get::<Transform>(e).unwrap().position
}

pub(super) fn apart(a: Vec3, b: Vec3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

fn uncouple(d: &mut Driver, target: Entity, front: bool) {
    let w = d.h.sim.world();
    let name_id = w.resource::<crate::truth::StringPool>().get("RPC_WantsUncouple");
    let m = rsf_net::RpcMessage { entity: ctx::net_id(w, target), name_id, args: vec![u8::from(front)] };
    d.h.send(1, rsf_net::Payload::encode(&m).unwrap());
}

pub(super) fn has(d: &Driver, e: Entity, flag: i32) -> bool {
    ctx::has(d.h.sim.world(), e, flag)
}

pub(super) fn drive_into_it(physx: bool, along: bool) -> (Driver, Entity, i32) {
    let mut d = aboard(physx, LINE, 5.0, true, 100);
    // facing back, the wagon's front coupling (8.176) is the near one
    let wagon = wagon(&mut d, 5.0 + COUPLED + 3.0, along);
    let stood = at(&d, wagon);
    d.hold(0, 40);
    assert!(apart(stood, at(&d, wagon)) < 0.05, "a standing wagon moved");
    let near = if along { RESERVED3 } else { RESERVED2 };
    assert!(!has(&d, wagon, near), "coupled from 3 m");
    d.start(1);
    for _ in 0..400 {
        d.hold(0, 1);
        if has(&d, d.car, RESERVED2) {
            break;
        }
    }
    assert!(has(&d, d.car, RESERVED2) && has(&d, wagon, near), "physx {physx}, along {along}: not coupled, {} m apart", apart(d.at(), at(&d, wagon)));
    (d, wagon, near)
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_workcart_couples_with_a_wagon_and_a_player_uncouples_it() {
    both(|physx| {
        for along in [true, false] {
            let (mut d, wagon, near) = drive_into_it(physx, along);
            let from = at(&d, wagon);
            let id = |e: Entity| ctx::net_id(d.h.sim.world(), e);
            let saved = d.h.sim.world().get::<crate::entity::saved::Restored>(wagon).unwrap().0.base_train.clone().expect("baseTrain");
            let coupled = if along { saved.rear_coupling_id } else { saved.front_coupling_id };
            assert_eq!(coupled.0, id(d.car), "the wagon's baseTrain names another car");
            d.hold(0, 80);
            let went = apart(from, at(&d, wagon));
            println!("measured physx {physx} along {along}: the wagon went {went} m, {} m from the workcart, {} m/s", apart(d.at(), at(&d, wagon)), d.speed());
            assert!(went > 3.0, "the wagon stays, {went} m");
            assert!((apart(d.at(), at(&d, wagon)) - COUPLED).abs() < 0.3, "{} m apart", apart(d.at(), at(&d, wagon)));
            d.tap(BACKWARD, 3);
            d.hold(0, 200);
            assert!(d.speed() < -0.5, "{} m/s", d.speed());
            assert!((apart(d.at(), at(&d, wagon)) - COUPLED).abs() < 0.3, "pulled: {} m apart", apart(d.at(), at(&d, wagon)));
            let car = d.car;
            uncouple(&mut d, car, true);
            assert!(!has(&d, car, RESERVED2) && !has(&d, wagon, near), "still coupled");
            d.hold(0, 100);
            println!("measured physx {physx} along {along}: {} m apart 6 s after uncoupling", apart(d.at(), at(&d, wagon)));
            assert!(apart(d.at(), at(&d, wagon)) > COUPLED + 1.0, "it still follows");
        }
    });
}
