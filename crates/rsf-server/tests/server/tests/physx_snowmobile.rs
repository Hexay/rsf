//! A player on a snowmobile the PhysX scene simulates (`rsf.physx.rides`): mount and fuel RPCs, then the keys held in the ticks.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::{A_ID, Harness, packets, tick_with};
use super::physx_heli::flat;
use super::physx_player_boat::{boot, one_scene};
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};
use rsf_vehicle::input::button::{BACKWARD, FORWARD, RIGHT};

const SNOWMOBILE: &str = "assets/content/vehicles/snowmobiles/snowmobile.prefab";
const TICK: Duration = Duration::from_micros(62_500);

struct Rider {
    h: Harness,
    stream: rsf_net::TickStream,
    sled: Entity,
    player: Entity,
}

fn beside_a_snowmobile() -> Rider {
    let mut sim = boot();
    let w = sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = true;
    let at = flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(SNOWMOBILE).expect(SNOWMOBILE);
    let sled = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + 0.5, at.z), Vec3::ZERO).unwrap();
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    let beside = Vec3::new(at.x - 1.5, at.y + 0.1, at.z);
    let w = h.sim.world_mut();
    let player = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    w.get_mut::<Transform>(player).unwrap().position = beside;
    let (stream, _) = h.wake(1, beside);
    let mut r = Rider { h, stream, sled, player };
    r.hold(0, 32);
    r
}

impl Rider {
    fn rpc(&mut self, name_id: u32) -> Vec<crate::net::NetCommand> {
        let entity = ctx::net_id(self.h.sim.world(), self.sled);
        let m = rsf_net::RpcMessage { entity, name_id, args: vec![] };
        self.h.send(1, rsf_net::Payload::encode(&m).unwrap())
    }

    fn opens_the_tank(&mut self) -> bool {
        let [ask, open] = ["RPC_OpenFuel", "RPC_OpenLootPanel"].map(|n| self.h.sim.world().resource::<crate::truth::StringPool>().get(n));
        let mut out = self.rpc(ask);
        out.extend(self.h.advance(TICK));
        packets(&out, 1).iter().any(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == open))
    }

    fn mount(&mut self) {
        self.rpc(RPC_WANTS_MOUNT);
        let seat = crate::vehicle::seats_of(self.h.sim.world_mut(), self.sled)[0];
        assert_eq!(mounted_on(self.h.sim.world(), seat), Some(self.player), "not in the driver's seat");
    }

    fn hold(&mut self, buttons: i32, ticks: u32) {
        for _ in 0..ticks {
            let at = self.h.sim.world().get::<Transform>(self.player).unwrap().position;
            let t = tick_with(&mut self.stream, at, Vec3::ZERO, buttons);
            self.h.send(1, t);
            self.h.advance(TICK);
        }
    }

    fn transform(&self) -> Transform {
        *self.h.sim.world().get::<Transform>(self.sled).unwrap()
    }

    /// Metres a second along its nose.
    fn speed(&self) -> f32 {
        let v = crate::vehicle::car_px::velocity(self.h.sim.world(), self.sled).expect("not in the scene");
        let q = crate::entity::bounds::rotation_of(self.h.sim.world(), self.sled);
        v.dot(q.rotate(rsf_physics::v3(0.0, 0.0, 1.0)))
    }
}

/// `DoTerrainCheck` on a building block: its collider's own PhysicMaterial, which grips as a road does.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_snowmobile_grips_a_concrete_foundation() {
    let _lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = true;
    let at = flat(w);
    let spawn = |w: &mut World, name: &str, up: f32| {
        let id = w.resource::<crate::truth::Prefabs>().id_of(name).expect(name);
        crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + up, at.z), Vec3::ZERO).unwrap()
    };
    let block = spawn(w, "assets/prefabs/building core/foundation/foundation.prefab", 0.3);
    let own = w.get::<crate::entity::Networkable>(block).unwrap().prefab_id;
    let models: Vec<u32> = crate::building::skin::models(w, block).map_or(vec![own], |m| m.into_iter().map(|m| m.0).collect());
    let mut phys = w.resource_mut::<crate::physics::Physics>();
    let library = std::sync::Arc::make_mut(&mut phys.library);
    for id in models {
        let parts = library.prefab(id).map_or(0, <[_]>::len);
        library.surfaces_mut().insert(id, &vec!["concrete".to_owned(); parts]);
    }
    let sled = spawn(w, SNOWMOBILE, 0.8);
    let mut h = Harness::from_sim(sim);
    (0..16).for_each(|_| drop(h.advance(TICK)));
    let terrain = &h.sim.world().get::<crate::vehicle::engine::Engine>(sled).unwrap().0.terrain;
    assert_eq!((terrain.material.as_deref(), terrain.surface), (Some("concrete"), rsf_vehicle::terrain::Surface::Road));
}

/// `RPC_OpenFuel`: the driver's only.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn only_the_driver_opens_a_snowmobiles_tank() {
    let _lock = one_scene();
    let mut r = beside_a_snowmobile();
    assert!(!r.opens_the_tank());
    r.mount();
    assert!(r.opens_the_tank());
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_driver_rides_a_snowmobile() {
    let _lock = one_scene();
    let mut r = beside_a_snowmobile();
    let start = r.transform();
    r.mount();
    r.hold(FORWARD, 32);
    assert!(r.speed().abs() < 0.1, "{} m/s without fuel", r.speed());
    crate::vehicle::engine::add_fuel(r.h.sim.world_mut(), r.sled, 100).expect("a tank");
    r.hold(0, 2);
    r.hold(FORWARD, 96);
    let (ahead, at) = (r.speed(), r.transform());
    let gone = (at.position.x - start.position.x).hypot(at.position.z - start.position.z);
    println!("snowmobile: {ahead:.2} m/s, {gone:.2} m after 6 s");
    assert!(ahead > 4.0 && gone > 8.0, "{ahead} m/s after {gone} m");
    r.hold(FORWARD | RIGHT, 24);
    let turned = (r.transform().rotation.y - at.rotation.y).rem_euclid(360.0);
    assert!((5.0..180.0).contains(&turned), "turned {turned} degrees");
    let before = r.speed();
    r.hold(BACKWARD, 16);
    assert!(r.speed() < before - 2.0, "braked from {before} to {}", r.speed());
}
