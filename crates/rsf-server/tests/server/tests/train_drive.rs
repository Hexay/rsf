//! A player at the controls of a workcart in the 1000 map's tunnels: mount RPC and button ticks, nothing called inside.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_vehicle::input::button::{BACKWARD, FORWARD, LEFT, RIGHT};
use rsf_vehicle::train::ZERO;

use super::harness::{A_ID, Harness, tick_with};
use super::train_space::{WORKCART, boot_with};
use crate::base::flags::ON;
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::math::Vec3;
use crate::truth::trains::TrainTracks;
use crate::vehicle::engine::Engine;
use crate::vehicle::engine::train_signal::TrackUser;
use crate::vehicle::engine::train_track::point_and_tangent_world;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};

const TICK: Duration = Duration::from_micros(62_500);

pub(super) struct Driver {
    pub h: Harness,
    stream: rsf_net::TickStream,
    pub car: Entity,
    pub player: Entity,
}

/// A workcart `dist` along `spline`, facing along it or back, a player at its controls and `fuel` in its tank.
pub(super) fn aboard(physx: bool, spline: usize, dist: f32, along: bool, fuel: i32) -> Driver {
    let mut d = in_cab(physx, spline, dist, along);
    if fuel > 0 {
        crate::vehicle::engine::add_fuel(d.h.sim.world_mut(), d.car, fuel).expect("a tank");
    }
    assert!(d.takes_the_controls(), "not at the controls");
    d
}

/// [`aboard`] before the mount: the player stands in the cab.
pub(super) fn in_cab(physx: bool, spline: usize, dist: f32, along: bool) -> Driver {
    let mut sim = boot_with("m2-26139947/proceduralmap.1000.12345.289.map", |c| {
        c.physx = physx;
        c.physx_rides = physx;
    });
    let w = sim.world_mut();
    let (at, tangent) = point_and_tangent_world(w.resource::<TrainTracks>(), spline, dist);
    let facing = if along { tangent } else { -tangent };
    let rot = crate::math::unity::euler_angles(crate::math::unity::look_rotation(facing, rsf_physics::Vec3::UP));
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(WORKCART).unwrap();
    let car = crate::entity::spawn::create_entity(w, prefab, Vec3::new(at.x, at.y, at.z), rot.into()).unwrap();
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    let w = h.sim.world_mut();
    let seat = crate::vehicle::seats_of(w, car)[0];
    let beside = crate::entity::bounds::world_frame(w, seat).0;
    let beside = Vec3::new(beside.x, beside.y, beside.z);
    let player = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    w.get_mut::<Transform>(player).unwrap().position = beside;
    let (stream, _) = h.wake(1, beside);
    for _ in 0..4 {
        h.advance(TICK);
    }
    Driver { h, stream, car, player }
}

impl Driver {
    fn rpc(&mut self, name_id: u32) -> Vec<crate::net::NetCommand> {
        let entity = ctx::net_id(self.h.sim.world(), self.car);
        let m = rsf_net::RpcMessage { entity, name_id, args: vec![] };
        self.h.send(1, rsf_net::Payload::encode(&m).unwrap())
    }

    fn takes_the_controls(&mut self) -> bool {
        self.rpc(RPC_WANTS_MOUNT);
        let seat = crate::vehicle::seats_of(self.h.sim.world_mut(), self.car)[0];
        mounted_on(self.h.sim.world(), seat) == Some(self.player)
    }

    /// Whether the tank's panel opens.
    fn opens_the_tank(&mut self) -> bool {
        let id = |d: &Driver, name: &str| d.h.sim.world().resource::<crate::truth::StringPool>().get(name);
        let (ask, open) = (id(self, "RPC_OpenFuel"), id(self, "RPC_OpenLootPanel"));
        let mut out = self.rpc(ask);
        out.extend(self.h.advance(TICK));
        super::harness::packets(&out, 1).iter().any(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == open))
    }

    /// One tick of the driver and one fixed step: what the server sent.
    pub fn tick(&mut self, buttons: i32) -> Vec<crate::net::NetCommand> {
        let at = self.h.sim.world().get::<Transform>(self.player).unwrap().position;
        let t = tick_with(&mut self.stream, at, Vec3::ZERO, buttons);
        let mut out = self.h.send(1, t);
        out.extend(self.h.advance(TICK));
        out
    }

    pub fn hold(&mut self, buttons: i32, ticks: u32) {
        for _ in 0..ticks {
            self.tick(buttons);
        }
    }

    pub fn tap(&mut self, button: i32, times: u32) {
        for _ in 0..times {
            self.hold(button, 1);
            self.hold(0, 1);
        }
    }

    fn train(&self) -> &rsf_vehicle::train::Train {
        &self.h.sim.world().get::<Engine>(self.car).unwrap().0.train
    }

    pub fn speed(&self) -> f32 {
        self.train().ct.track_speed
    }

    pub fn at(&self) -> Vec3 {
        self.h.sim.world().get::<Transform>(self.car).unwrap().position
    }

    fn on(&self) -> bool {
        ctx::has(self.h.sim.world(), self.car, ON)
    }

    fn section(&self) -> usize {
        self.h.sim.world().get::<TrackUser>(self.car).unwrap().spline
    }

    /// Started, the throttle `notches` ahead.
    pub fn start(&mut self, notches: i32) {
        self.tap(FORWARD, 1);
        self.hold(0, 20);
        assert!(self.on(), "engine off");
        for _ in 0..notches {
            self.tap(FORWARD, 1);
        }
        assert_eq!(self.train().throttle, ZERO + notches);
    }

    pub fn full_ahead(&mut self) {
        self.start(3);
    }
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    (a.x - b.x).hypot(a.z - b.z)
}

/// The physx build runs the test in both modes.
pub(super) fn both(test: impl Fn(bool)) {
    test(false);
    #[cfg(feature = "physx")]
    {
        let _lock = super::physx_player_boat::one_scene();
        test(true);
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_driver_starts_a_workcart_brakes_and_reverses_it() {
    both(|physx| {
        let mut d = aboard(physx, 30, 5.0, true, 0);
        d.tap(FORWARD, 1);
        d.hold(0, 20);
        assert!(!d.on(), "started without fuel");
        crate::vehicle::engine::add_fuel(d.h.sim.world_mut(), d.car, 100).expect("a tank");
        let from = d.at();
        d.full_ahead();
        d.hold(0, 96);
        let ahead = d.speed();
        println!("physx {physx}: {ahead} m/s after {} m, section {}", flat(from, d.at()), d.section());
        assert!(ahead > 5.0 && flat(from, d.at()) > 20.0, "{ahead} m/s, {} m", flat(from, d.at()));
        d.tap(BACKWARD, 3);
        assert_eq!(d.train().throttle, ZERO);
        d.hold(0, 16);
        let coasting = d.speed();
        assert!(coasting > 0.0 && coasting < ahead, "coasting at {coasting} after {ahead}");
        // held: a notch at once, one after 0.55 s, then one every 0.15 s
        d.hold(BACKWARD, 32);
        assert_eq!(d.train().throttle, ZERO - 3);
        d.hold(0, 160);
        let fuel = d.train().syncs[0];
        println!("physx {physx}: coasting {coasting}, astern {}, fuel {fuel}", d.speed());
        assert!(d.speed() < -5.0, "astern at {}", d.speed());
        assert!((90..100).contains(&fuel), "fuel {fuel}");
    });
}

/// `mustMountFromPlatform` and `lootablesAreOnPlatform`: from the cab (`TrainTriggerParent`), not from beside it.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_workcart_is_fuelled_and_boarded_from_its_own_platform_only() {
    let mut d = in_cab(false, 30, 5.0, true);
    assert_eq!(crate::parent::of(d.h.sim.world(), d.player).map(|p| p.entity), Some(d.car));
    assert!(d.opens_the_tank(), "from the cab");
    let (at, rot) = crate::entity::bounds::world_frame(d.h.sim.world(), d.car);
    let beside = at + rot.rotate(rsf_physics::v3(2.2, 0.1, 3.45));
    crate::entity::antihack::teleport(d.h.sim.world_mut(), d.player, Vec3::new(beside.x, beside.y, beside.z));
    for _ in 0..4 {
        d.h.advance(TICK);
    }
    assert!(crate::parent::of(d.h.sim.world(), d.player).is_none());
    assert!(!d.opens_the_tank(), "from the ground");
    assert!(!d.takes_the_controls(), "from the ground");
}

/// Spline 34's far end forks into 22 and 23.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_drivers_left_and_right_pick_the_branch_of_a_junction() {
    both(|physx| {
        let taken = [LEFT, RIGHT].map(|button| {
            let mut d = aboard(physx, 34, 12.0, true, 100);
            let fork = [22, 23];
            d.full_ahead();
            let mut ticks = 0;
            while !fork.contains(&d.section()) && ticks < 400 {
                d.hold(button, 1);
                ticks += 1;
            }
            println!("physx {physx}: button {button} section {} after {ticks} ticks at {:?}", d.section(), d.at());
            d.section()
        });
        // `nextTracks[0]` is 23
        assert_eq!(taken, [23, 22]);
    });
}

/// `BaseTrainUpdate`: network time and both bogie yaws, every 0.15 s (+-0.02) while the cart moves.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_moving_workcart_tells_clients_how_its_bogies_turn() {
    both(|physx| {
        let mut d = in_cab(physx, 34, 12.0, true);
        crate::vehicle::engine::add_fuel(d.h.sim.world_mut(), d.car, 100).expect("a tank");
        let name =d.h.sim.world().resource::<crate::truth::StringPool>().get("BaseTrainUpdate");
        let turns =|d: &mut Driver, ticks: u32| -> Vec<[f32; 3]> {
            let out: Vec<_> = (0..ticks).flat_map(|_| d.tick(0)).collect();
            super::harness::packets(&out, 1)
                .iter()
                .filter_map(|p| match p {
                    rsf_net::Packet::RpcMessage(r) if r.name_id == name => Some(&r.args),
                    _ => None,
                })
                .map(|a| {
                    assert_eq!(a.len(), 12);
                    [0, 4, 8].map(|i| f32::from_le_bytes(a[i..i + 4].try_into().unwrap()))
                })
                .collect()
        };
        assert_eq!(turns(&mut d, 32), [[0.0f32; 3]; 0], "asleep and empty");
        assert!(d.takes_the_controls(), "not at the controls");
        assert!(!turns(&mut d, 32).is_empty(), "no sleep under a driver");
        d.full_ahead();
        let sent = turns(&mut d, 160);
        println!("physx {physx}: {} in 10 s, last {:?}", sent.len(), sent.last());
        assert!((58..=78).contains(&sent.len()), "{} in 10 s", sent.len());
        assert!(sent.windows(2).all(|w| w[0][0] < w[1][0]), "time stands still");
        assert!(sent.iter().any(|s| s[1].abs() > 0.5 && s[2].abs() > 0.5), "no bogie turned in the curve");
        // left at the end of the line it sleeps after two steps at rest, not after `SleepAll`'s 10 s
        let mut d = aboard(physx, 28, 90.0, true, 100);
        d.full_ahead();
        d.hold(0, 80);
        assert!(d.speed() < 0.2 && d.train().ct.last_moving_time > 0.0, "{} m/s", d.speed());
        let seat = crate::vehicle::seats_of(d.h.sim.world_mut(), d.car)[0];
        let entity = ctx::net_id(d.h.sim.world(), seat);
        let m = rsf_net::RpcMessage { entity, name_id: crate::vehicle::mount::RPC_WANTS_DISMOUNT, args: vec![] };
        d.h.send(1, rsf_net::Payload::encode(&m).unwrap());
        assert_ne!(mounted_on(d.h.sim.world(), seat), Some(d.player), "still at the controls");
        d.hold(0, 4);
        assert_eq!(turns(&mut d, 32), [[0.0f32; 3]; 0], "at rest and empty");
    });
}

/// Spline 28 has no next track.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_workcart_stops_at_the_end_of_the_line() {
    both(|physx| {
        let mut d = aboard(physx, 28, 2.0, true, 100);
        d.full_ahead();
        let mut top = 0.0f32;
        for _ in 0..320 {
            d.hold(0, 1);
            top = top.max(d.speed());
        }
        let (w, end) = (d.h.sim.world(), 28);
        let user = *w.get::<TrackUser>(d.car).unwrap();
        let length = w.resource::<TrainTracks>().datas[w.resource::<TrainTracks>().splines[end].data].length;
        println!("physx {physx}: top {top}, at {user:?} of {length}, speed {}", d.speed());
        assert!(top > 1.0);
        assert_eq!(user.spline, end);
        let rest = d.at();
        d.hold(0, 32);
        assert!(flat(rest, d.at()) < 0.5, "still moving: {rest:?} to {:?}", d.at());
        d.tap(BACKWARD, 6);
        d.hold(0, 96);
        assert!(flat(rest, d.at()) > 5.0, "stuck at the end");
    });
}
