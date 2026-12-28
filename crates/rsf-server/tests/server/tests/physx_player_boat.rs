//! A finished player boat's PhysX body on the real map: `PlayerBoat.Init` over blocks spawned at sea.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};

use crate::item_physics::physx::{PhysxBody, Scene};
use crate::math::Vec3;
use crate::sim::Sim;

const BOAT: u32 = 2_179_628_445;
const HULL: u32 = 1_540_660_144;
const SAIL: u32 = 60_611_771;
const WALL: u32 = 2_311_084_464;
const FLOOR: u32 = 4_147_664_966;
const WHEEL: u32 = 1_346_716_961;
/// Open sea.
const AT: Vec3 = Vec3 { x: -700.0, y: 0.0, z: 0.0 };

const FIXED: Duration = Duration::from_micros(62_500);

/// One PxFoundation per process: a second live scene is refused and its boat stands still.
fn one_scene() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gotcha: `sim` drops before `_lock`.
struct Built {
    sim: Sim,
    _lock: MutexGuard<'static, ()>,
    boat: Entity,
    hulls: Vec<Entity>,
    sail: Entity,
    step: u32,
    /// Frames per fixed step; the last one runs it.
    frames: u32,
}

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// With the building data: a block without it has no skin, so no colliders.
fn boot() -> Sim {
    super::player_water::boot_with(|c| {
        c.physx = true;
        c.building = Some(root().join(crate::config::DEFAULT_BUILDING));
    })
}

/// The capture's sea: `weather.ocean_scale 0` still has its spectrum's waves (up to 0.4 m), at a real time 3600 s ahead.
fn waves_of_scale_0(w: &mut World) {
    use crate::metabolism::tod::{TimeCurves, TodClock};
    w.insert_resource(TodClock::load(638_000_000_000_000_000, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 45.0));
    crate::metabolism::weather::load(w, &root().join("out/truth/26139947/weather.json"));
    w.resource_mut::<crate::conn::convars::ConsoleVars>().set("weather.ocean_scale", "0");
    w.insert_resource(crate::sim::RealTimeSkew(3600.0));
    assert_eq!(crate::metabolism::weather::ocean_scale(w), Some(0.0));
}

impl Built {
    /// The boat of data/scenarios/boat-motion.txt, its first fixed step at 7.5625 s as vanilla's.
    #[allow(clippy::excessive_precision)] // the poses as the scenario spells them
    fn as_captured(offsets: Vec<f32>) -> Built {
        let lock = one_scene();
        let mut sim = boot();
        waves_of_scale_0(sim.world_mut());
        let mut step = 0;
        while step <= 120 {
            sim.step(FIXED * step, Vec::new());
            step += 1;
        }
        let w = sim.world_mut();
        let spawn = |w: &mut World, prefab, x: f32, y: f32, [a, b, c]: [f32; 3]| {
            let turn = crate::math::unity::builtins::euler3(a, b, c);
            crate::entity::spawn::create_entity_rotated(w, prefab, Vec3::new(x, y, -908.0), turn).unwrap()
        };
        const Q: f32 = 90.00000762939453;
        const WHEEL_YAW: f32 = 1.001791224553017e-05;
        let blocks = [
            spawn(w, HULL, -900.0, 0.5, [0.0; 3]),
            spawn(w, HULL, -897.0, 0.49999988079071045, [5.008956577512436e-06, Q, -5.008956122765085e-06]),
            spawn(w, FLOOR, -900.0, 3.5, [0.0, Q, 0.0]),
            spawn(w, WALL, -901.5, 0.5, [0.0, 180.0, 0.0]),
        ];
        for &b in &blocks {
            crate::building::skin::update_skin(w, b, true);
        }
        let wheel = spawn(w, WHEEL, -900.0, 0.6100000143051147, [0.0, WHEEL_YAW, 0.0]);
        let sail = spawn(w, SAIL, -897.0, 0.6099998950958252, [-3.440283308009384e-06, 15.944314002990723, -6.1922319218865596e-06]);
        let boat = spawn(w, BOAT, f32::from_bits(0xc460_a666), 0.0, [0.0, WHEEL_YAW, 0.0]);
        w.get_mut::<crate::vehicle::Vehicle>(boat).unwrap().buoyancy_offsets = offsets;
        crate::vehicle::player_boat::init(w, boat, &blocks, &[wheel, sail], rsf_physics::v3(3.0, 2.95, 1.5));
        Built { sim, _lock: lock, boat, hulls: blocks[..2].to_vec(), sail, step, frames: 2 }
    }

    /// A row of `n` hulls along x with a sail on it, made a boat as `BoatBuildingStation.CreateBoat` does.
    fn new(n: usize) -> Built {
        let lock = one_scene();
        let mut sim = boot();
        let w = sim.world_mut();
        let half = 1.5 * n as f32;
        let spawn = |w: &mut World, prefab, x: f32, y: f32| crate::entity::spawn::create_entity(w, prefab, Vec3::new(AT.x + x, AT.y + y, AT.z), Vec3::ZERO).unwrap();
        let hulls: Vec<Entity> = (0..n).map(|i| spawn(w, HULL, 3.0 * i as f32 + 1.5 - half, 0.0)).collect();
        for &h in &hulls {
            crate::building::skin::update_skin(w, h, true);
        }
        let sail = spawn(w, SAIL, 0.0, 0.1);
        let boat = spawn(w, BOAT, 0.0, 0.0);
        crate::vehicle::player_boat::init(w, boat, &hulls, &[sail], rsf_physics::v3(half, 1.4, 1.5));
        let mut built = Built { sim, _lock: lock, boat, hulls, sail, step: 0, frames: 1 };
        built.run(1);
        built
    }

    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            for left in (0..self.frames).rev() {
                self.sim.step(FIXED * self.step - FIXED / self.frames * left, Vec::new());
            }
            self.step += 1;
        }
    }

    fn body(&self) -> u32 {
        match self.sim.world().get::<PhysxBody>(self.boat) {
            Some(&PhysxBody::Live { id, .. }) => id,
            b => panic!("not in the scene: {b:?}"),
        }
    }
}

impl Built {
    fn position(&self, e: Entity) -> Vec3 {
        self.sim.world().get::<crate::entity::Transform>(e).unwrap().position
    }
}

/// `CalculateBuoyancy` and `linearDamping` 1.5: the boat rides on its own nine points where it was made, its blocks with it.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_finished_boat_floats_on_the_spot() {
    let mut b = Built::new(2);
    let hull = b.position(b.hulls[0]);
    b.run(480);
    let at = b.position(b.boat);
    assert!(at.y.abs() < 1.5, "afloat at {at:?}");
    assert!((at.x - AT.x).hypot(at.z - AT.z) < 1.0, "on the spot: {at:?}");
    let carried = b.position(b.hulls[0]);
    assert!((carried.y - hull.y - at.y).abs() < 0.5 && carried.y != hull.y, "its hull with it: {hull:?} to {carried:?}, the boat at {at:?}");
}

/// A `pbody` line's f32 words after `tag`.
fn words(line: &str, tag: &str, n: usize) -> Vec<f32> {
    let after = line.split_whitespace().skip_while(|w| *w != tag).skip(1);
    after.take(n).map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap())).collect()
}

/// `BakeDragAngles` on the same boat, bit for bit.
/// TODO(exact): along the boat ours is 0.9592383 and 0.95923835, vanilla's 0.95923865 and 0.9592387; the other six agree.
#[test]
#[ignore = "not exact yet; needs out/boat-motion/det3.pbody.txt, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_boats_hull_drags_as_vanillas_did() {
    let text = std::fs::read_to_string(root().join("out/boat-motion/det3.pbody.txt")).unwrap();
    let of = |tag: &str, n| words(text.lines().find(|l| l.contains(tag)).unwrap(), tag, n);
    let mut b = Built::as_captured(of("pbody-offsets", 9));
    b.run(1);
    let ours = crate::item_physics::physx::player_boat_step::drag_table(b.sim.world(), b.boat);
    assert_eq!(ours, Some(&of("pbody-drag", 8)[..]));
}

/// Vanilla's boat of data/scenarios/boat-motion.txt afloat on its sea, bit for bit: its mass frame, then position,
/// velocity and spin after each fixed step until `BuoyancySleep` makes it kinematic.
/// TODO(exact): fails from step 0 by an ulp or so: the tensor's last bits (item_physics/physx/player_boat.rs).
#[test]
#[ignore = "not exact yet; needs out/boat-motion/det3.pbody.txt, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_boat_floats_as_vanillas_did() {
    let text = std::fs::read_to_string(root().join("out/boat-motion/det3.pbody.txt")).unwrap();
    let offsets = text.lines().find(|l| l.contains("pbody-offsets")).unwrap();
    let mut steps: Vec<&str> = text.lines().filter(|l| l.contains(" pbody pb ")).collect();
    steps.dedup_by_key(|l| words(l, "t", 1)[0]);
    steps.retain(|l| words(l, "inv", 4)[3] != 0.0);
    let mut b = Built::as_captured(words(offsets, "pbody-offsets", 9));
    let (mut first, mut most) = (None, [0.0f32; 3]);
    for (i, line) in steps.iter().enumerate() {
        b.run(1);
        let id = b.body();
        let s = &b.sim.world().non_send::<Scene>().world;
        if i == 0 {
            let m = s.mass_frame(id);
            let tensor: Vec<f32> = words(line, "inv", 3).iter().map(|x| 1.0 / x).collect();
            eprintln!("tensor {:?} {:?}, vanilla's {tensor:?} {:?}", m.inertia, &m.com_pose[3..], words(line, "cm", 4));
        }
        let st = s.state(id);
        let ours = [st.p.to_vec(), st.v.to_vec(), st.w.to_vec()];
        let vanilla = [words(line, "b2w", 7)[4..].to_vec(), words(line, "v", 3), words(line, "w", 3)];
        if first.is_none() && ours != vanilla {
            first = Some(format!("step {i} of {}: {ours:?}, vanilla's {vanilla:?}", steps.len()));
        }
        for (m, (a, b)) in most.iter_mut().zip(ours.iter().zip(&vanilla)) {
            *m = a.iter().zip(b).fold(*m, |m, (a, b)| m.max((a - b).abs()));
        }
    }
    assert_eq!(first, None, "greatest difference in position, velocity, spin: {most:?}");
}

/// `CalcSailsForces`: a lowered sail drives the boat along the sail's forward (+z).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_lowered_sail_drives_the_boat() {
    let mut b = Built::new(2);
    b.run(240);
    let from = b.position(b.boat);
    b.sim.world_mut().resource_mut::<crate::conn::convars::ConsoleVars>().set("playerboat.powerdownonnoplayers", "false");
    crate::deployable::ctx::set(b.sim.world_mut(), b.sail, crate::base::flags::RESERVED3, true);
    b.run(160);
    let to = b.position(b.boat);
    assert!(to.z - from.z > 8.0, "sailed from {from:?} to {to:?}");
    assert!((to.x - from.x).abs() < (to.z - from.z) / 4.0, "ahead: {from:?} to {to:?}");
}

impl Built {
    /// `steering` for 5 s: the spin about y after it, and the steering then.
    fn steered(&mut self, steering: f32) -> (f32, f32) {
        self.sim.world_mut().resource_mut::<crate::conn::convars::ConsoleVars>().set("playerboat.powerdownonnoplayers", "false");
        self.sim.world_mut().get_mut::<crate::vehicle::Vehicle>(self.boat).unwrap().boat_steering = steering;
        self.run(80);
        let w = self.sim.world();
        (w.non_send::<Scene>().world.state(self.body()).w[1], crate::vehicle::player_boat_steering::of(w, self.boat))
    }
}

/// `RudderTorque` alone, no sail down.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_turned_wheel_turns_the_boat() {
    let mut b = Built::new(2);
    let still = b.steered(0.0).0;
    let (left, kept) = b.steered(1.0);
    assert!(left < still - 0.01 && kept == 1.0, "against the steering: {still} to {left}");
    let right = b.steered(-1.0).0;
    assert!(right > still + 0.01, "{still} to {right}");
}

/// `BaseBoat.VehicleFixedUpdate`: no thrust and the rudder in its deadzone.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_wheel_hardly_turned_is_centred() {
    assert_eq!(Built::new(2).steered(0.019).1, 0.0);
}

/// `ParentBlockTriggers` with the real skins: hull_square's 3 m box from its deck up.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn each_hull_brings_its_parent_trigger() {
    let b = Built::new(2);
    let triggers = &b.sim.world().get::<crate::vehicle::Vehicle>(b.boat).unwrap().block_triggers;
    let boxes: Vec<_> = triggers.iter().map(|t| (t.center, t.size, t.mesh)).collect();
    let near = |a: Vec3, b: rsf_physics::Vec3| (rsf_physics::Vec3::from(a) - b).length() < 1e-3;
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    for (x, (center, size, mesh)) in [-1.5f32, 1.5].into_iter().zip(boxes) {
        assert!(near(Vec3::new(x, 1.5, 0.0), center) && near(Vec3::new(3.0, 3.0, 3.0), size) && mesh.is_none(), "{center:?} {size:?}");
    }
}

/// `CalculateMass`: 100 a hull, at least 1000; `BaseBoat.ServerInit`'s centre of mass, the hulls' own tensor.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_finished_boat_joins_with_its_blocks_mass() {
    for (hulls, mass) in [(2, 1000.0f32), (12, 1200.0)] {
        let mut b = Built::new(hulls);
        b.run(2);
        let m = b.sim.world().non_send::<Scene>().world.mass_frame(b.body());
        // PhysX keeps the inverse mass
        assert_eq!(m.mass, 1.0 / (1.0 / mass), "{hulls} hulls");
        assert_eq!(m.com_pose[..3], [0.0; 3]);
        // a row along x: hard to turn about y and z, and longer rows harder
        let [x, y, z] = m.inertia;
        let (least, most) = (x.min(y).min(z), x.max(y).max(z));
        assert!(least > 1.0 && most > least * 1.2, "the blocks' tensor: {:?}", m.inertia);
    }
}
