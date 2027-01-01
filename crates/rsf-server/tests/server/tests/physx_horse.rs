//! A player on a horse the PhysX scene simulates (`rsf.physx.rides`): the mount RPC, then the keys held in the ticks.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::{A_ID, Harness, tick_with};
use super::physx_heli::flat;
use super::physx_player_boat::{boot, one_scene};
use crate::entity::Transform;
use crate::math::Vec3;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};
use rsf_vehicle::input::button::{BACKWARD, FORWARD, RIGHT, SPRINT};

const HORSE: &str = "assets/content/vehicles/horse/ridablehorse.prefab";
const TICK: Duration = Duration::from_micros(62_500);

pub(super) struct Rider {
    pub h: Harness,
    stream: rsf_net::TickStream,
    pub horse: Entity,
    pub player: Entity,
}

impl Rider {
    /// On a horse of its own on flat ground, by the mount RPC.
    pub fn mounted() -> Rider {
        Rider::on(HORSE)
    }

    /// As `mounted`, on a vehicle of that prefab.
    pub fn on(prefab: &str) -> Rider {
        Rider::with_rides(prefab, true)
    }

    /// On a horse without `rsf.physx.rides`.
    pub fn unsimulated() -> Rider {
        Rider::with_rides(HORSE, false)
    }

    fn with_rides(prefab: &str, rides: bool) -> Rider {
        let mut sim = boot();
        let w = sim.world_mut();
        w.resource_mut::<crate::config::ServerConfig>().physx_rides = rides;
        let at = flat(w);
        let id = w.resource::<crate::truth::Prefabs>().id_of(prefab).expect(prefab);
        let horse = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + 0.1, at.z), Vec3::ZERO).unwrap();
        let mut h = Harness::from_sim(sim);
        h.join(1, A_ID);
        let beside = Vec3::new(at.x - 1.2, at.y + 0.1, at.z);
        let w = h.sim.world_mut();
        let player = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
        w.get_mut::<Transform>(player).unwrap().position = beside;
        // a moved player's group follows 5 s later (`GROUP_UPDATE_DELAY`), till then it may not see a car (range Small)
        crate::entity::player::update_network_group(w, player);
        let (stream, _) = h.wake(1, beside);
        let mut r = Rider { h, stream, horse, player };
        r.hold(0, 32);
        r.mount();
        r
    }

    pub fn mount(&mut self) {
        let entity = crate::deployable::ctx::net_id(self.h.sim.world(), self.horse);
        self.h.send(1, super::metabolism_fixture::rpc(entity, RPC_WANTS_MOUNT, vec![]));
        assert!(self.rides(), "not in the saddle");
    }

    pub fn dismount(&mut self) {
        let seat = crate::vehicle::seats_of(self.h.sim.world_mut(), self.horse)[0];
        let entity = crate::deployable::ctx::net_id(self.h.sim.world(), seat);
        self.h.send(1, super::metabolism_fixture::rpc(entity, crate::vehicle::mount::RPC_WANTS_DISMOUNT, vec![]));
        assert!(!self.rides(), "still in the saddle");
    }

    /// Gets off; then another horse spawned `up` metres over the ground six metres away, the player beside it.
    pub fn beside_a_new_one(&mut self, up: f32) {
        self.dismount();
        let at = self.at().position;
        let w = self.h.sim.world_mut();
        let id = w.resource::<crate::truth::Prefabs>().id_of(HORSE).unwrap();
        let (x, ground) = (at.x + 6.0, w.resource::<crate::world::WorldInfo>().height.height(at.x + 6.0, at.z));
        self.horse = crate::entity::spawn::create_entity(w, id, Vec3::new(x, ground + up, at.z), Vec3::ZERO).unwrap();
        w.get_mut::<Transform>(self.player).unwrap().position = Vec3::new(x - 1.2, ground + 0.1, at.z);
        crate::entity::player::update_network_group(w, self.player);
    }

    /// Whether the player sits in the saddle or a driver's seat.
    pub fn rides(&mut self) -> bool {
        let points = crate::vehicle::base_vehicle::all_mount_points(self.h.sim.world_mut(), self.horse);
        points.into_iter().any(|(seat, drives)| drives && mounted_on(self.h.sim.world(), seat) == Some(self.player))
    }

    /// Lifted there, at rest.
    pub fn put(&mut self, at: Vec3) {
        self.h.sim.world_mut().get_mut::<Transform>(self.horse).unwrap().position = at;
        self.hold(0, 1);
    }

    pub fn has(&self, flag: i32) -> bool {
        crate::base::flags::has(self.h.sim.world(), self.horse, flag)
    }

    pub fn health(&self, e: Entity) -> f32 {
        crate::combat::state::health(self.h.sim.world(), e)
    }

    /// What the server sent meanwhile.
    pub fn hold(&mut self, buttons: i32, ticks: u32) -> Vec<crate::net::NetCommand> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            let at = self.h.sim.world().get::<Transform>(self.player).unwrap().position;
            let t = tick_with(&mut self.stream, at, Vec3::ZERO, buttons);
            out.extend(self.h.send(1, t));
            out.extend(self.h.advance(TICK));
        }
        out
    }

    pub fn at(&self) -> Transform {
        *self.h.sim.world().get::<Transform>(self.horse).unwrap()
    }

    fn ground_angle(&self) -> f32 {
        self.h.sim.world().get::<crate::vehicle::engine::Engine>(self.horse).unwrap().0.horse.run.ground_angle
    }

    /// Metres a second along its nose.
    pub fn speed(&self) -> f32 {
        let v = crate::vehicle::car_px::velocity(self.h.sim.world(), self.horse).expect("not in the scene");
        let q = crate::entity::bounds::rotation_of(self.h.sim.world(), self.horse);
        v.dot(q.rotate(rsf_physics::v3(0.0, 0.0, 1.0)))
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rider_gets_off_where_the_horse_has_run_to() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let start = r.at().position;
    r.hold(FORWARD | SPRINT, 80);
    r.hold(BACKWARD, 32);
    let w = r.h.sim.world_mut();
    let seat = crate::vehicle::seats_of(w, r.horse)[0];
    let entity = crate::deployable::ctx::net_id(w, seat);
    let off = |a: Vec3, b: Vec3| (a.x - b.x).hypot(a.z - b.z);
    let saddle = crate::entity::bounds::world_frame(w, seat).0;
    let m = rsf_net::RpcMessage { entity, name_id: crate::vehicle::mount::RPC_WANTS_DISMOUNT, args: vec![] };
    r.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    let (horse, player) = (r.at().position, r.h.sim.world().get::<Transform>(r.player).unwrap().position);
    println!("horse: ran {:.1} m, saddle {:.2} m from it, rider {:.2} m, health {}", off(horse, start), off(saddle.into(), horse), off(player, horse), r.health(r.player));
    assert!(!r.rides() && r.health(r.player) > 0.0, "died getting off");
    assert!(off(horse, start) > 15.0 && off(saddle.into(), horse) < 1.0 && off(player, horse) < 3.0);
}

/// On its own a led horse walks at 2 m/s at most; past 5 m the lead drags it with 5000 N.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_led_horse_is_pulled_past_five_metres() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let seat = crate::vehicle::seats_of(r.h.sim.world_mut(), r.horse)[0];
    let entity = crate::deployable::ctx::net_id(r.h.sim.world(), seat);
    let m = rsf_net::RpcMessage { entity, name_id: crate::vehicle::mount::RPC_WANTS_DISMOUNT, args: vec![] };
    r.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    assert!(!r.rides());
    // the RPC: tests/horse_lead.rs
    crate::vehicle::horse_lead::set_leading(r.h.sim.world_mut(), r.horse, Some(r.player));
    let mut fastest = [0.0f32; 2];
    for (i, far) in [4.6, 6.0].into_iter().enumerate() {
        for _ in 0..32 {
            let (at, q) = crate::entity::bounds::world_frame(r.h.sim.world(), r.horse);
            let leader = at + q.rotate(rsf_physics::v3(0.0, 0.0, 1.0 + far));
            r.h.sim.world_mut().get_mut::<Transform>(r.player).unwrap().position = leader.into();
            r.h.advance(TICK);
            fastest[i] = fastest[i].max(r.speed());
        }
    }
    println!("horse: led {:.2} m/s, pulled {:.2} m/s", fastest[0], fastest[1]);
    assert!(fastest[0] < 2.6 && fastest[1] > fastest[0] + 0.5, "{fastest:?}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rider_gallops_a_horse() {
    let _lock = one_scene();
    let mut r = Rider::mounted();
    let start = r.at();
    r.hold(BACKWARD, 48);
    let (back, angle, fell) = (r.speed(), r.ground_angle(), start.position.y - r.at().position.y);
    println!("horse: backs at {back:.2} m/s, ground {angle:.1} degrees, {fell:.2} m down");
    // past 1.3 m/s vanilla pushes forward by 1 m/s² per m/s, so downhill gravity along the slope sets the limit
    let limit = 1.3 + if fell > 0.0 { 9.81 * angle.to_radians().sin() } else { 0.0 };
    assert!((-limit..-0.9).contains(&back), "backs at {back} m/s, {limit} at most");
    r.hold(0, 16);
    r.hold(FORWARD, 48);
    let walk = r.speed();
    r.hold(FORWARD | SPRINT, 80);
    let gallop = r.speed();
    let far = r.at();
    let gone = (far.position.x - start.position.x).hypot(far.position.z - start.position.z);
    println!("horse: walks {walk:.2} m/s, gallops {gallop:.2} m/s, {gone:.2} m, y {:.2} from {:.2}", far.position.y, start.position.y);
    assert!((1.5..2.5).contains(&walk), "walks {walk} m/s");
    assert!(gallop > 8.0 && gone > 20.0, "gallops {gallop} m/s, {gone} m");
    r.hold(FORWARD | RIGHT, 16);
    let turned = (r.at().rotation.y - far.rotation.y).rem_euclid(360.0);
    assert!((10.0..180.0).contains(&turned), "turned {turned} degrees");
    r.hold(0, 160);
    let rest = r.speed();
    assert!(rest.abs() < 0.2, "still at {rest} m/s, 10 s after the keys");
    r.hold(BACKWARD, 48);
    println!("horse: turned {turned:.1}, rests at {rest:.3}, backs at {:.2} m/s, ground {:.1} degrees", r.speed(), r.ground_angle());
}
