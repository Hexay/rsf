//! The boats' side of `physx_one_step`: `BaseBoat.VehicleFixedUpdate`'s records into the PhysX body, its Buoyancy and the sea.

use bevy_ecs::prelude::*;
use rsf_physics::quat;
use serde_json::Value;

use super::physx_one_step::Row;
use super::physx_one_step_dpv as dpv;
use super::physx_one_step_record::Rec;
use super::physx_one_step_sub as sub;
use crate::entity::Transform;
use crate::item_physics::physx::{Scene, push};
use crate::math::Vec3;
use crate::vehicle::engine::Engine;
use crate::watch::Field;

const FIELDS: [&str; 10] = [
    "buoyancy.submergedFraction",
    "buoyancy.buoyancyScale",
    "buoyancy.timeInWater",
    "buoyancy.points.*.randomOffset",
    "buoyancy.points.*.wasSubmergedLastFrame",
    "rigidBody.linearDamping",
    "rigidBody.angularDamping",
    "buoyancy.enabled",
    // not in a submarine's record
    "buoyancy.<timeOutOfWater>k__BackingField",
    "buoyancy.<BuoyancyPriority>k__BackingField",
];
/// What the step sets again: the largest difference is the `own` term.
const OWN: [&str; 4] = ["rigidBody.linearDamping", "rigidBody.angularDamping", "buoyancy.buoyancyScale", "buoyancy.submergedFraction"];

fn field(w: &World, e: Entity, path: &str) -> &'static Field {
    let mut all = crate::probe::inventory::iter::<Field>();
    all.find(|f| f.path == path && (f.read)(w, e).is_some()).unwrap_or_else(|| panic!("no {path}"))
}

fn set(w: &mut World, e: Entity, path: &str, v: &Value) {
    let write = field(w, e, path).set.unwrap();
    write(w, e, v).unwrap_or_else(|err| panic!("{path}: {err}"));
}

/// Vanilla's sea: the save's weather and clock.
pub fn load_sea(w: &mut World) {
    let climate = super::physx_player_boat::root().join(crate::config::DEFAULT_CLIMATE);
    crate::metabolism::climate::load(w, &climate);
    println!("ocean scale {:?}", crate::metabolism::weather::ocean_scale(w));
}

pub fn state(w: &World, e: Entity) -> rsf_physx::State {
    let id = push::body(w, e).expect("left the scene").id;
    w.get_non_send::<Scene>().unwrap().world.state(id)
}

/// The step reads the sea of the frame before its own.
pub fn sea_clock(w: &mut World, r: &Rec, next: &Rec) {
    let now = crate::determinism::start::time(w);
    let frame = (next.realtime - r.realtime) / (next.frame - r.frame).max(1) as f32;
    w.insert_resource(crate::sim::RealTimeSkew(r.realtime - frame - now));
}

pub fn put(w: &mut World, e: Entity, r: &Rec, next: &Rec) {
    let now = crate::determinism::start::time(w);
    sea_clock(w, r, next);
    crate::combat::hurt::set_health(w, e, r.f("_health"));
    for path in &FIELDS[..if r.is_sub() || r.is_dpv() { 8 } else { FIELDS.len() }] {
        if r.is_dpv() && *path == "buoyancy.timeInWater" {
            continue; // not recorded; no force reads it
        }
        set(w, e, path, r.raw(path));
    }
    // the noise runs on `Time.fixedTime`, whose grid isn't the frames'
    let late = r.time - (crate::clocks::fixed::fixed_time(w) + 0.0625);
    if let Some(offsets) = shifted(w, e, late, r) {
        set(w, e, "buoyancy.points.*.randomOffset", &offsets);
    }
    let v = &mut w.get_mut::<Engine>(e).unwrap().0;
    if r.is_sub() {
        sub::model(&mut v.sub, r, late);
    } else if r.is_dpv() {
        dpv::model(&mut v.sub, r, late);
    } else if r.is("Kayak") {
        // what `fixedDragUpdate` gave the step: its clock isn't recorded
        v.kayak.drag = Some((now, next.damping.unwrap()[0]));
    } else {
        // recorded past RHIB.VehicleFixedUpdate's own MoveTowards
        let b = &mut v.boat;
        (b.gas_pedal, b.target_gas, b.steering) = (r.f("gasPedal"), r.f("gasPedal"), r.f("steering"));
        b.last_had_driver = r.f("lastHadDriverTime") - late;
    }
    let (p, q) = (r.position, r.rotation);
    let id = push::body(w, e).expect("not in the scene").id;
    if let Some(mut t) = w.get_mut::<Transform>(e) {
        t.position = Vec3::new(p[0], p[1], p[2]);
        t.rotation = rsf_unity::rot::euler_angles(quat(q[0], q[1], q[2], q[3])).into();
    }
    let mut s = w.get_non_send_mut::<Scene>().unwrap();
    s.world.set_body_pose(id, [p[0], p[1], p[2], q[0], q[1], q[2], q[3]], true);
    s.world.set_velocity(id, r.velocity, r.spin);
}

/// The points' offsets moved by what `late` seconds are in each one's noise.
fn shifted(w: &World, e: Entity, late: f32, r: &Rec) -> Option<Value> {
    let frequencies = crate::item_physics::physx::buoyancy_fields::wave_frequencies(w, e)?;
    let theirs: Vec<f32> = r.list("buoyancy.points.*.randomOffset");
    let ours = theirs.iter().zip(frequencies).map(|(o, f)| Value::String(format!("0x{:08x}", (o + late * f).to_bits())));
    Some(Value::Array(ours.collect()))
}

pub fn kind(r: &Rec) -> String {
    if r.is_sub() {
        return sub::kind(r);
    }
    if r.is_dpv() {
        return dpv::kind(r);
    }
    let on = if r.flags & crate::base::flags::ON != 0 { "on" } else { "off" };
    let low = if r.raw("buoyancy.<BuoyancyPriority>k__BackingField") == &Value::from(1) { " low" } else { "" };
    let dry = if r.f("buoyancy.submergedFraction") < 1.0 { " part" } else { "" };
    let steer = if r.f("steering") == 0.0 { "" } else { " turn" };
    format!("{on} gas{:+.1}{steer}{dry}{low}", r.f("gasPedal"))
}

pub fn own_state(w: &World, e: Entity, next: &Rec) -> (f32, String) {
    let (mut off, mut note) = match next {
        n if n.is_sub() => sub::own_state(w, e, n),
        n if n.is_dpv() => dpv::own_state(w, e, n),
        _ => (0.0f32, String::new()),
    };
    for path in OWN {
        let ours = match (field(w, e, path).read)(w, e) {
            Some(crate::probe::V::F32(x)) => x,
            _ => f32::NAN,
        };
        let theirs = next.f(path);
        off = off.max((ours - theirs).abs());
        note += &format!("{} {ours}/{theirs} ", path.rsplit('.').next().unwrap());
    }
    (off, note)
}

pub fn median(rows: &[&Row], term: usize) -> f32 {
    let mut s: Vec<f32> = rows.iter().map(|r| r.off[term].abs()).collect();
    s.sort_by(f32::total_cmp);
    s[s.len() / 2]
}

/// Free steps of the four recorded boats: metres per second ahead and up, millimetres of place. Kayak steps without a
/// stroke (its impulse isn't in the record) and Low ones apart.
#[test]
#[ignore = "needs out/botfarm/boats-drive-v1, out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_boats_step_is_vanillas() {
    let run = super::physx_player_boat::root().join("out/botfarm/boats-drive-v1");
    // the rowboat meets a junk pile's raft at 45.94 s
    for (uid, until, low) in [(24990, 45.9, false), (24999, f32::MAX, false), (25010, f32::MAX, false), (25015, f32::MAX, false), (25015, f32::MAX, true)] {
        let all = super::physx_one_step::measured(&run, uid);
        let rows: Vec<&Row> = all.iter().filter(|r| r.t < until && r.kind.contains("low") == low).collect();
        let [ahead, up, place, own] = [0, 2, 6, 8].map(|term| median(&rows, term));
        println!("measured {uid} low {low}, {} steps: ahead {ahead} m/s, up {up} m/s, place {place} mm, own {own}", rows.len());
        assert!(rows.len() > 100 && ahead < 0.002 && up < 0.02 && place < 2.0 && own < 1e-3, "{uid} low {low}");
    }
}

/// Where a mount finds the driver's seat for a player looking along +z.
pub fn beside_wheel(w: &mut World, e: Entity) -> (Vec3, Entity) {
    if crate::deployable::ctx::is(w, e, "DiverPropulsionVehicle") {
        let p = crate::entity::bounds::world_frame(w, e).0;
        return (Vec3::new(p.x, p.y, p.z - 1.2), e);
    }
    let seat = crate::vehicle::seats_of(w, e).into_iter().find(|&s| crate::vehicle::is_driver_seat(w, e, s)).unwrap();
    let p = crate::entity::bounds::world_frame(w, seat).0;
    if crate::item_physics::physx::sub_drive::holds(w, e) {
        // a player inside the hull doesn't see it
        return (Vec3::new(p.x + 2.2, p.y, p.z), seat);
    }
    // a tugboat's wheelhouse has no room behind the wheel
    let back = if crate::deployable::ctx::is(w, e, "Tugboat") { 0.0 } else { 1.0 };
    (Vec3::new(p.x, p.y, p.z - back), seat)
}
