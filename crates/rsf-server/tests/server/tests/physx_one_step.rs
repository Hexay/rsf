//! One step of ours from each recorded step of a driven vehicle of vanilla's (docs/server/PHYSX.md § One step): the
//! probe's body, inputs and wheel state go into our entity, one fixed step runs, the next record says what it had to be.
//! It reports and asserts nothing about the errors.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, quat, v3};

use super::harness::{A_ID, Harness};
use super::physx_one_step_balloon as balloon;
use super::physx_one_step_boat as boat;
use super::physx_one_step_horse as horse;
use super::physx_one_step_record::{Rec, load};
use crate::entity::Transform;
use crate::entity::player::Player;
use crate::item_physics::physx::cars;
use crate::math::Vec3;
use crate::vehicle::engine::Engine;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};

const TICK: Duration = Duration::from_micros(62_500);
const TERMS: [&str; 12] =
    ["ahead m/s", "side m/s", "up m/s", "pitch deg/s", "yaw deg/s", "roll deg/s", "place mm", "aim deg", "own", "sidecar m/s", "sidecar deg/s", "sidecar mm"];

pub(super) struct Row {
    pub t: f32,
    pub kind: String,
    /// Ours less vanilla's, as [`TERMS`].
    pub off: [f32; 12],
    note: String,
}

fn put(w: &mut World, e: Entity, r: &Rec, next: &Rec) {
    for bit in (0..32).map(|b| 1i32 << b) {
        crate::base::flags::set_local(w, e, bit, r.flags & bit != 0);
    }
    assert_eq!(crate::base::flags::get(w, e), r.flags);
    if r.is_boat() {
        return boat::put(w, e, r, next);
    }
    if r.is_balloon() {
        return balloon::put(w, e, r, next);
    }
    if r.is("RidableHorse") {
        boat::sea_clock(w, r, next);
        crate::combat::hurt::set_health(w, e, r.f("_health"));
    }
    {
        let v = &mut w.get_mut::<Engine>(e).unwrap().0;
        r.model(v, next);
    }
    let (q, now) = (r.rotation, crate::determinism::start::time(w));
    // the damping refresh keeps its own clock over there: the step gets what that one simulated with
    if let (Some(_), Some(st)) = (next.damping, &mut w.get_mut::<Engine>(e).unwrap().0.car.physics) {
        st.water_checked_at = Some(now);
    }
    cars::with_car(w, e, |px, c| {
        if let Some([linear, angular]) = next.damping {
            px.set_damping(c.id, linear, angular);
        }
        px.set_body_pose(c.id, [r.position[0], r.position[1], r.position[2], q[0], q[1], q[2], q[3]], true);
        px.set_velocity(c.id, r.velocity, r.spin);
        if let (Some(d), Some((pose, v, spin))) = (&c.door, r.sidecar()) {
            px.set_body_pose(d.id, pose, true);
            px.set_velocity(d.id, v, spin);
        }
    })
    .expect("not in the scene");
    cars::write_back(w);
}

fn compare(w: &World, e: Entity, r: &Rec, next: &Rec) -> Row {
    let st = if r.is_boat() || r.is_balloon() { boat::state(w, e) } else { cars::state(w, e).expect("left the scene") };
    let q = quat(next.rotation[0], next.rotation[1], next.rotation[2], next.rotation[3]);
    let local = |a: [f32; 3], b: [f32; 3]| -> [f32; 3] {
        let d = v3(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
        [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)].map(|axis: PVec3| d.dot(q.rotate(axis)))
    };
    let (dv, dw) = (local(st.v, next.velocity), local(st.w, next.spin).map(f32::to_degrees));
    let place = (0..3).map(|i| (st.p[i] - next.position[i]).powi(2)).sum::<f32>().sqrt() * 1000.0;
    let same = (0..4).map(|i| st.q[i] * next.rotation[i]).sum::<f32>().abs().min(1.0);
    let v = &w.get::<Engine>(e).unwrap().0;
    let (own, mut note) = match r {
        r if r.is_boat() => boat::own_state(w, e, next),
        r if r.is_balloon() => balloon::own_state(w, e, next),
        _ => next.own_state(v),
    };
    let _ = write!(note, " on {}", below(w, e));
    let [cart_v, cart_w, cart_place] = sidecar(w, e, next);
    let off = [dv[2], dv[0], dv[1], dw[0], dw[1], dw[2], place, 2.0 * same.acos().to_degrees(), own, cart_v, cart_w, cart_place];
    Row { t: r.time, kind: r.kind(), off, note }
}

/// `RSF_PX_CONTACTS=1`: where the step began, where it had to end and ended (place, velocity, spin), and ours' contact points.
fn print_step(w: &World, e: Entity, r: &Rec, next: &Rec) {
    let Some(st) = cars::state(w, e) else { return };
    println!("step {:.4} from {:?} {:?} {:?}", r.time, r.position, r.velocity, r.spin);
    println!("  vanilla {:?} {:?} {:?}\n  ours    {:?} {:?} {:?}", next.position, next.velocity, next.spin, st.p, st.v, st.w);
    let scene = w.non_send::<crate::item_physics::physx::Scene>();
    let Some(id) = scene.cars.iter().find(|c| c.e == e).and_then(|c| i32::try_from(c.id).ok()) else { return };
    for p in scene.world.contacts().iter().filter(|p| p.a == id || p.b == id) {
        println!("  contact {} {} {:?}", p.a, p.b, p.points);
    }
}

/// How far a sidecar's own body is off: m/s, deg/s, mm.
fn sidecar(w: &World, e: Entity, next: &Rec) -> [f32; 3] {
    let (Some((pose, v, spin)), Some(scene)) = (next.sidecar(), w.get_non_send::<crate::item_physics::physx::Scene>()) else { return [0.0; 3] };
    let Some(door) = scene.cars.iter().find(|c| c.e == e).and_then(|c| c.door.as_ref()) else { return [f32::NAN; 3] };
    let st = scene.world.state(door.id);
    let apart = |a: &[f32], b: &[f32]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
    [apart(&st.v, &v), apart(&st.w, &spin).to_degrees(), apart(&st.p, &pose) * 1000.0]
}

/// What the terrain check's ray finds: the entity's prefab or the map's collider, its layer and height below the pivot.
fn below(w: &World, e: Entity) -> String {
    let (pos, q) = crate::entity::bounds::world_frame(w, e);
    let up = q.rotate(v3(0.0, 1.0, 0.0));
    let filter = rsf_physics::QueryFilter::mask(161_546_241);
    let Some(hit) = w.resource::<crate::physics::Physics>().world.raycast(pos + up * 0.5, -up, 1.5, &filter) else { return "nothing".into() };
    let owner = w.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(hit.owner)).copied();
    let id = owner.and_then(|o| w.get::<crate::entity::Networkable>(o)).map(|n| n.prefab_id);
    let name = id.map(|id| w.resource::<crate::truth::StringPool>().name(id).to_owned());
    let name = name.unwrap_or_else(|| format!("{:?}", hit.collider));
    format!("{} layer {} at {:.3}", name.rsplit('/').next().unwrap(), hit.layer, hit.distance - 0.5)
}

fn summary(rows: &[Row]) -> String {
    let mut out = String::new();
    let mut kinds: Vec<&str> = rows.iter().map(|r| r.kind.as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    kinds.insert(0, "all");
    for k in kinds {
        let of: Vec<&Row> = rows.iter().filter(|r| k == "all" || r.kind == k).collect();
        let _ = write!(out, "{k} ({} steps), median/p90/max:", of.len());
        let shown = |i: usize| k == "all" || matches!(i, 0 | 4 | 6 | 8);
        for (i, name) in TERMS.iter().enumerate().filter(|t| shown(t.0)) {
            let mut s: Vec<f32> = of.iter().map(|r| r.off[i].abs()).collect();
            s.sort_by(f32::total_cmp);
            let _ = write!(out, " {name} {:.4}/{:.4}/{:.4}", s[s.len() / 2], s[s.len() * 9 / 10], s[s.len() - 1]);
        }
        out.push('\n');
    }
    for (i, name) in TERMS.iter().enumerate() {
        if let Some(r) = rows.iter().find(|r| r.off[i] != 0.0) {
            let _ = writeln!(out, "first not equal: {name} at {:.4} s, {:+.6} ({})", r.t, r.off[i], r.kind);
        }
        let mut by: Vec<&Row> = rows.iter().collect();
        by.sort_by(|a, b| b.off[i].abs().total_cmp(&a.off[i].abs()));
        let worst: Vec<String> = by.iter().take(4).map(|r| format!("{:.4} s {:+.4}", r.t, r.off[i])).collect();
        let _ = writeln!(out, "  worst: {}", worst.join(", "));
    }
    out
}

/// A `clear`'s x, z and radius.
type Clear = [f32; 3];
/// What a script puts in a vehicle's way: the console's name and the prefab.
const SPAWNS: [(&str, &str); 2] = [
    ("foundation", "assets/prefabs/building core/foundation/foundation.prefab"),
    ("barricade.concrete", "assets/prefabs/deployable/barricades/barricade.concrete.prefab"),
];
/// A spawn's prefab, place and yaw.
type Floor = (&'static str, [f32; 3], f32);

/// What `data/repro/<name>.txt`, played in run `<name>-v<n>`, does to the ground its vehicles meet.
fn scene(run: &Path) -> (Vec<Clear>, Vec<Floor>) {
    let name = run.file_name().unwrap().to_str().unwrap().rsplit_once("-v").expect("<script>-v<n>").0;
    let text = std::fs::read_to_string(super::physx_player_boat::root().join(format!("data/repro/{name}.txt"))).unwrap();
    let list = |s: &str| s.split([',', ' ']).filter_map(|n| n.parse::<f32>().ok()).collect::<Vec<_>>();
    let (mut at, mut clears, mut floors) = ([0.0; 2], Vec::new(), Vec::new());
    for line in text.lines() {
        if let Some(to) = line.strip_prefix("teleport ") {
            at = list(to)[..2].try_into().unwrap();
        } else if let Some(r) = line.strip_prefix("try clear ") {
            clears.push([at[0], at[1], r.parse().unwrap()]);
        } else if let Some((name, at)) = line.strip_prefix("console entity.spawn ").and_then(|s| s.split_once(' '))
            && let Some(&(_, prefab)) = SPAWNS.iter().find(|s| s.0 == name)
        {
            let n = list(at);
            floors.push((prefab, [n[0], n[1], n[2]], n[3].atan2(n[5])));
        }
    }
    (clears, floors)
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// `RSF_ONE_STEP` a botfarm run with probe.jsonl, `RSF_ONE_STEP_UID` the vehicle, `RSF_ONE_STEP_OUT` the rows' csv.
#[test]
#[ignore = "a report: needs RSF_ONE_STEP and RSF_ONE_STEP_UID"]
fn one_step_from_every_recorded_step() {
    let (Some(run), Some(uid)) = (var("RSF_ONE_STEP").map(PathBuf::from), var("RSF_ONE_STEP_UID")) else { return };
    let rows = measured(&run, uid.parse().unwrap());
    if let Some(out) = var("RSF_ONE_STEP_OUT") {
        let mut csv = format!("t;kind;{};note\n", TERMS.join(";"));
        for r in &rows {
            let off: Vec<String> = r.off.iter().map(|x| format!("{x:.6}")).collect();
            let _ = writeln!(csv, "{:.4};{};{};{}", r.t, r.kind, off.join(";"), r.note);
        }
        std::fs::write(out, csv).unwrap();
    }
    println!("{}", summary(&rows));
}

/// Every recorded step of vehicle `uid` of botfarm run `run`, ours against the next record.
pub(super) fn measured(run: &Path, uid: u64) -> Vec<Row> {
    let _lock = super::physx_player_boat::one_scene();
    let recs = load(&run.join("r1/probe.jsonl"), uid);
    let map = std::fs::read_dir(run.join("vanilla")).unwrap().flatten().map(|f| f.path()).find(|p| p.extension().is_some_and(|x| x == "map")).unwrap();
    let mut sim = super::player_water::boot_with(|c| {
        c.map = map;
        c.save = Some(run.join("r1/window.sav"));
        c.physx = true;
        c.physx_rides = true;
        c.building = Some(super::physx_player_boat::root().join(crate::config::DEFAULT_BUILDING));
    });
    let w = sim.world_mut();
    let first = &recs[0];
    let spawn = |w: &mut World, name: &str, [x, y, z]: [f32; 3], q: [f32; 4]| {
        let id = w.resource::<crate::truth::Prefabs>().id_of(name).expect(name);
        crate::entity::spawn::create_entity_rotated(w, id, Vec3::new(x, y, z), quat(q[0], q[1], q[2], q[3])).unwrap()
    };
    let (clears, floors) = scene(run);
    let mut roots = w.query_filtered::<(Entity, &Transform), (With<crate::entity::Networkable>, Without<Player>, Without<crate::weapons::world_object::Parented>)>();
    let clear = |t: &Transform| clears.iter().any(|&[x, z, r]| (t.position.x - x).hypot(t.position.z - z) < r);
    let cleared: Vec<Entity> = roots.iter(w).filter(|r| clear(r.1)).map(|r| r.0).collect();
    println!("cleared {}, floors {}", cleared.len(), floors.len());
    cleared.into_iter().for_each(|r| crate::entity::kill::kill(w, r));
    for (prefab, at, yaw) in floors {
        let half = yaw / 2.0;
        spawn(w, prefab, at, [0.0, half.sin(), 0.0, half.cos()]);
    }
    let e = spawn(w, first.prefab(), first.position, if first.is_boat() { [0.0, 0.0, 0.0, 1.0] } else { first.rotation });
    let horse = first.is("RidableHorse");
    if first.is_boat() || horse {
        boat::load_sea(w);
    }
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    let w = h.sim.world_mut();
    let left = quat(first.rotation[0], first.rotation[1], first.rotation[2], first.rotation[3]).rotate(v3(-1.3, 0.1, 0.0));
    let beside = Vec3::new(first.position[0] + left.x, first.position[1] + left.y, first.position[2] + left.z);
    let (beside, seat) = match first {
        r if r.is_boat() => boat::beside_wheel(w, e),
        _ => (beside, crate::vehicle::seats_of(w, e).first().copied().unwrap_or(Entity::PLACEHOLDER)),
    };
    let player = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    w.get_mut::<Transform>(player).unwrap().position = beside;
    h.wake(1, beside);
    (0..24).for_each(|_| drop(h.advance(TICK)));
    let wheels = first.is("Bike") || first.is("ModularCar");
    if !wheels && !first.is_balloon() {
        let entity = crate::deployable::ctx::net_id(h.sim.world(), e);
        h.send(1, rsf_net::Payload::encode(&rsf_net::RpcMessage { entity, name_id: RPC_WANTS_MOUNT, args: vec![] }).unwrap());
        assert_eq!(mounted_on(h.sim.world(), seat), Some(player), "not in the driver's seat");
    }
    crate::vehicle::engine::add_fuel(h.sim.world_mut(), e, 100);
    let (mut rows, mut run) = (Vec::new(), 0);
    for (r, next) in recs.iter().zip(&recs[1..]) {
        // ours has its rider already, theirs sleeps
        if (next.time - r.time - 0.0625).abs() > 1e-3 || r.asleep || (horse && next.asleep) {
            run = 0;
            continue;
        }
        if horse && run == 0 {
            // `ApplyBuoyancy` waves with `Time.time`
            let now = crate::determinism::start::time(h.sim.world());
            h.advance(Duration::from_secs_f32(r.time - 0.0625 - now));
            crate::clocks::fixed::set_last_step(h.sim.world_mut(), Some(r.time - 0.0625));
        }
        if wheels {
            super::physx_one_step_wheels::seat(h.sim.world_mut(), e, player, next);
        }
        if horse {
            horse::seat(h.sim.world_mut(), e, player, next);
        }
        put(h.sim.world_mut(), e, r, next);
        if horse {
            horse::lead(h.sim.world_mut(), e, player, r, next);
        }
        h.advance(TICK);
        if var("RSF_PX_CONTACTS").is_some() {
            print_step(h.sim.world(), e, r, next);
        }
        run += 1;
        // GetGroundHit is the step before's, its suspension speed from the step before that: neither is there after a gap
        if !wheels || run > 2 {
            rows.push(compare(h.sim.world(), e, r, next));
        }
    }
    rows
}
