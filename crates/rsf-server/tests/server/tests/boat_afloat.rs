//! A player at the helm of a boat afloat off the 1000 map: mount, fuel and engine RPCs and button ticks, nothing called
//! inside.

use std::sync::MutexGuard;
use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_vehicle::input::button::{FORWARD, LEFT};

use super::harness::{A_ID, Harness, tick_holding};
use crate::base::flags::ON;
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::inventory::PlayerInventory;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};

const TICK: Duration = Duration::from_micros(62_500);
const LOW_GRADE: i32 = -946_369_541;
pub(super) const ROWBOAT: &str = "assets/content/vehicles/boats/rowboat/rowboat.prefab";
const RHIB: &str = "assets/content/vehicles/boats/rhib/rhib.prefab";
const TUGBOAT: &str = "assets/content/vehicles/boats/tugboat/tugboat.prefab";
/// Open sea.
const MOORING: Vec3 = Vec3::new(-700.0, 0.0, 0.0);

/// Gotcha: `h` drops before `_lock`.
pub(super) struct Skipper {
    pub h: Harness,
    stream: rsf_net::TickStream,
    pub boat: Entity,
    pub player: Entity,
    pub held: u64,
    /// How far the boat went up and down in the last second before anyone was near.
    pub bobbed: f32,
    _lock: MutexGuard<'static, ()>,
}

/// `path` spawned in the water, a player beside its first seat after `adrift` fixed steps.
pub(super) fn alongside(path: &str, adrift: u32) -> Skipper {
    let lock = super::physx_player_boat::one_scene();
    let log = std::env::var("RUST_LOG").unwrap_or_else(|_| "error,rsf_server::validate=debug".into());
    let _ = tracing_subscriber::fmt().with_env_filter(log).with_ansi(false).with_test_writer().try_init();
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = true;
        c.determ.start_follows = true;
    });
    let w = sim.world_mut();
    if adrift > 200 {
        // as `RunningServer::spawn` boots: it brings the InvokeHandler, whose `Buoyancy.CheckSleepState` sleeps boats
        crate::determinism::start::install_free(w);
    }
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
    let boat = crate::entity::spawn::create_entity(w, prefab, MOORING, Vec3::ZERO).unwrap();
    let mut h = Harness::from_sim(sim);
    let height = |h: &Harness| h.sim.world().get::<Transform>(boat).unwrap().position.y;
    let mut bobbed = 0.0f32;
    for i in 0..adrift {
        let before = height(&h);
        h.advance(TICK);
        bobbed = if i + 16 < adrift { 0.0 } else { bobbed + (height(&h) - before).abs() };
    }
    skipper(h, boat, bobbed, lock)
}

/// A player joins and is put beside the driver's seat of `boat`.
pub(super) fn skipper(mut h: Harness, boat: Entity, bobbed: f32, lock: MutexGuard<'static, ()>) -> Skipper {
    let beside = beside_seat(h.sim.world_mut(), boat);
    standing(h, boat, beside, bobbed, lock)
}

/// A player joins and is put at `beside`, near `boat`.
pub(super) fn standing(mut h: Harness, boat: Entity, beside: Vec3, bobbed: f32, lock: MutexGuard<'static, ()>) -> Skipper {
    h.join(1, A_ID);
    let player = h.sim.world().resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    let mut s = Skipper { h, stream: Default::default(), boat, player, held: 0, bobbed, _lock: lock };
    s.h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = beside;
    s.stream = s.h.wake(1, beside).0;
    for _ in 0..4 {
        s.h.advance(TICK);
    }
    s
}

/// A metre behind the driver's seat: the player looks along +z, at it.
fn beside_seat(w: &mut World, boat: Entity) -> Vec3 {
    let seat = crate::vehicle::seats_of(w, boat).into_iter().find(|&s| crate::vehicle::is_driver_seat(w, boat, s)).unwrap();
    let p = crate::entity::bounds::world_frame(w, seat).0;
    // a tugboat's wheelhouse has no room behind the wheel
    let back = if ctx::is(w, boat, "Tugboat") { 0.0 } else { 1.0 };
    Vec3::new(p.x, p.y, p.z - back)
}

impl Skipper {
    pub fn rpc(&mut self, target: Entity, name_id: u32, args: Vec<u8>) {
        let entity = ctx::net_id(self.h.sim.world(), target);
        let m = rsf_net::RpcMessage { entity, name_id, args };
        self.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    }

    pub fn call(&mut self, name: &str, args: Vec<u8>) {
        let id = self.h.sim.world().resource::<crate::truth::StringPool>().get(name);
        self.rpc(self.boat, id, args);
        self.hold(0, 1);
    }

    pub fn mount(&mut self) {
        self.rpc(self.boat, RPC_WANTS_MOUNT, vec![]);
        let seats = crate::vehicle::seats_of(self.h.sim.world_mut(), self.boat);
        let riders: Vec<_> = seats.iter().map(|&s| mounted_on(self.h.sim.world(), s)).collect();
        assert!(riders.contains(&Some(self.player)), "not aboard: {riders:?}");
        self.hold(0, 1);
    }

    pub fn give(&mut self, itemid: i32, amount: i32) -> u64 {
        let w = self.h.sim.world_mut();
        let item = crate::item_create::create(w, itemid, amount).unwrap();
        crate::gather::give::give_item(w, self.player, item, crate::gather::give::GiveReason::Generic);
        let inv = w.get::<PlayerInventory>(self.player).unwrap();
        inv.containers.0.iter().flat_map(|c| &c.items).find(|i| i.itemid == itemid).unwrap().uid
    }

    /// `RPC_OpenFuel`, then the client's MoveItem of a stack into the tank it opened.
    pub fn refuel(&mut self, amount: i32) {
        let uid = self.give(LOW_GRADE, amount);
        self.call("RPC_OpenFuel", vec![]);
        let w = self.h.sim.world();
        let tank = w.get::<crate::loot::panel::Looting>(self.player).and_then(|l| l.source).expect("the tank did not open");
        let into = w.get::<LootInventory>(tank).unwrap().0.uid;
        let args = [&uid.to_le_bytes()[..], &into.to_le_bytes(), &[u8::MAX], &amount.to_le_bytes(), &0i32.to_le_bytes()].concat();
        self.rpc(self.player, crate::entity::rpc_inventory::MOVE_ITEM, args);
        self.h.advance(TICK);
        let held = self.h.sim.world().get::<LootInventory>(tank).unwrap().0.items.first().map(|i| i.amount);
        assert_eq!(held, Some(amount), "the tank did not take it");
    }

    pub fn hold(&mut self, buttons: i32, ticks: u32) {
        self.hold_seeing(buttons, ticks);
    }

    /// [`Self::hold`] and all the server sent meanwhile.
    pub fn hold_seeing(&mut self, buttons: i32, ticks: u32) -> Vec<crate::net::NetCommand> {
        let mut sent = Vec::new();
        for _ in 0..ticks {
            let at = self.h.sim.world().get::<Transform>(self.player).unwrap().position;
            let t = tick_holding(&mut self.stream, at, Vec3::ZERO, buttons, self.held);
            sent.extend(self.h.send(1, t));
            sent.extend(self.h.advance(TICK));
        }
        sent
    }

    /// `global.teleportpos`.
    pub fn goes(&mut self, to: Vec3) {
        crate::entity::antihack::teleport(self.h.sim.world_mut(), self.player, to);
        self.hold(0, 1);
    }

    pub fn at(&self) -> Vec3 {
        self.h.sim.world().get::<Transform>(self.boat).unwrap().position
    }

    pub fn yaw(&self) -> f32 {
        self.h.sim.world().get::<Transform>(self.boat).unwrap().rotation.y
    }

    pub fn on(&self) -> bool {
        ctx::has(self.h.sim.world(), self.boat, ON)
    }
}

pub(super) fn flat(a: Vec3, b: Vec3) -> f32 {
    (a.x - b.x).hypot(a.z - b.z)
}

pub(super) fn turned(a: f32, b: f32) -> f32 {
    ((b - a + 540.0).rem_euclid(360.0) - 180.0).abs()
}

/// Mounted, fuelled, started, 8 s ahead and 4 s turning left.
fn sails(path: &str, adrift: u32, least: f32) {
    let mut s = alongside(path, adrift);
    let floats = s.at().y;
    assert_eq!(s.bobbed == 0.0, adrift > 200, "{path}: bobbed {} m", s.bobbed);
    s.mount();
    s.refuel(100);
    s.call("RPC_EngineToggle", vec![1]);
    assert!(s.on(), "{path}: engine off");
    let from = s.at();
    s.hold(FORWARD, 128);
    let ahead = flat(from, s.at());
    let yaw = s.yaw();
    s.hold(FORWARD | LEFT, 64);
    println!("measured {path}: y {floats}, {ahead} m ahead, turned {} deg", turned(yaw, s.yaw()));
    let near = crate::entity::close_connections::has_close_connections(s.h.sim.world(), s.at(), 100.0);
    assert!(ahead > least, "{path}: {ahead} m in 8 s, a player near: {near}");
    assert!(turned(yaw, s.yaw()) > 5.0, "{path}: turned {}", turned(yaw, s.yaw()));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rowboat_spawned_afloat_is_driven() {
    sails(ROWBOAT, 16, 10.0);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_tugboat_spawned_afloat_is_driven() {
    sails(TUGBOAT, 16, 10.0);
}

/// `Buoyancy.CheckSleepState` on a server booted as the binary boots.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_rowboat_and_a_rhib_left_alone_wake_for_a_player() {
    sails(ROWBOAT, 320, 10.0);
    sails(RHIB, 320, 10.0);
}

/// `Buoyancy.CheckSleepState`'s `DoCycle(forced: true)` once players arrive, on top of the woken step's own: vanilla's RHIB
/// (boats-drive-v1) rose at 0.36 m/s after one step.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_boat_starts_up_as_a_player_arrives() {
    let mut s = alongside(RHIB, 320);
    let mut last = s.at().y;
    let first = (0..160).find_map(|_| {
        s.hold(0, 1);
        let rose = s.at().y - std::mem::replace(&mut last, s.at().y);
        (rose != 0.0).then_some(rose)
    });
    let speed = first.expect("still asleep") / TICK.as_secs_f32();
    println!("measured {RHIB}: first step {speed} m/s");
    assert!(speed > 0.2, "{speed} m/s");
}

/// `Tugboat.BuoyancySleep` makes the Rigidbody kinematic, `BuoyancyWake` undoes it once a player is near.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_tugboat_left_alone_wakes_for_a_player() {
    sails(TUGBOAT, 320, 10.0);
}
