//! Two bodies of a recording from the second one's first step on (docs/server/PHYSX.md § One step): each step's contact
//! points and the second body's next pose. A report, it asserts nothing.

use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::quat;
use serde_json::Value;

use super::physx_one_step_record::floats;
use crate::entity::Transform;
use crate::entity::player::Player;
use crate::item_physics::physx::{Scene, cars, push};
use crate::math::Vec3;

const TICK: Duration = Duration::from_micros(62_500);
const PATHS: [&str; 2] = [
    "assets/content/vehicles/siegeweapons/batteringram/batteringram.entity.prefab",
    "assets/content/vehicles/scrap heli carrier/scraptransporthelicopter.prefab",
];

struct Step {
    time: f32,
    p: [f32; 3],
    q: [f32; 4],
    v: [f32; 3],
    w: [f32; 3],
}

fn step(r: &Value) -> Step {
    let core = r["core"].as_str().unwrap().as_bytes();
    let word = |i: usize| {
        let hex = std::str::from_utf8(&core[i * 8..i * 8 + 8]).unwrap();
        f32::from_bits(u32::from_str_radix(hex, 16).unwrap().swap_bytes())
    };
    let [time] = floats(&r["ft"]);
    Step { time, p: floats(&r["p"]), q: floats(&r["q"]), v: [20, 21, 22].map(word), w: [24, 25, 26].map(word) }
}

struct Recorded {
    name: String,
    /// RigidSim id: the higher one's body comes first in the pair's contacts.
    rid: u32,
    steps: Vec<Step>,
}

fn recorded(text: &str, uid: u64) -> Recorded {
    let mine = format!("\"id\":{uid},");
    let rows = |kind: &str| -> Vec<Value> {
        let kind = format!("{{\"k\":\"{kind}\"");
        text.lines().filter(|l| l.starts_with(&kind) && l.contains(&mine)).map(|l| serde_json::from_str(l).unwrap()).collect()
    };
    let body = &rows("body")[0];
    let rid = u32::try_from(body["rid"].as_u64().unwrap()).unwrap();
    Recorded { name: body["name"].as_str().unwrap().to_owned(), rid, steps: rows("step").iter().map(step).collect() }
}

fn spawn(w: &mut World, r: &Recorded, s: &Step) -> Entity {
    let path = PATHS.iter().find(|p| p.ends_with(&format!("/{}.prefab", r.name))).expect(&r.name);
    let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
    let e = crate::entity::spawn::create_entity_rotated(w, id, Vec3::new(s.p[0], s.p[1], s.p[2]), quat(s.q[0], s.q[1], s.q[2], s.q[3])).unwrap();
    assert!(w.non_send_mut::<Scene>().world.force_rigid_id(r.rid));
    crate::item_physics::physx::cars_before_fixed_update(w);
    let id = push::body(w, e).expect("not in the scene").id;
    assert_eq!(w.non_send::<Scene>().world.rigid_id(id, false), Some(r.rid));
    e
}

fn print_contacts(w: &World, id: u32, time: f32) {
    let id = i32::try_from(id).unwrap();
    for p in w.non_send::<Scene>().world.contacts().iter().filter(|p| p.a == id || p.b == id) {
        println!("contact {time} {} {} {:?}", p.a, p.b, p.points);
    }
}

/// `RSF_PAIR` a botfarm run with vanilla/bodysteps.jsonl, `RSF_PAIR_UIDS` "standing,spawned" net ids. `RSF_PX_CONTACTS=1`.
#[test]
#[ignore = "a report: needs RSF_PAIR and RSF_PAIR_UIDS"]
fn pair_from_its_first_recorded_step() {
    let var = |n: &str| std::env::var(n).ok();
    let (Some(run), Some(uids)) = (var("RSF_PAIR").map(PathBuf::from), var("RSF_PAIR_UIDS")) else { return };
    let _lock = super::physx_player_boat::one_scene();
    let text = std::fs::read_to_string(run.join("vanilla/bodysteps.jsonl")).unwrap();
    let mut both = uids.split(',').map(|u| recorded(&text, u.parse().unwrap()));
    let (under, over) = (both.next().unwrap(), both.next().unwrap());
    let first = &over.steps[0];
    let stood = under.steps.iter().find(|s| s.time == first.time).expect("the standing one sleeps");
    let map = std::fs::read_dir(run.join("vanilla")).unwrap().flatten().map(|f| f.path()).find(|p| p.extension().is_some_and(|x| x == "map")).unwrap();
    let mut sim = super::player_water::boot_with(|c| {
        c.map = map;
        c.save = Some(run.join("r1/window.sav"));
        c.physx = true;
        c.physx_rides = true;
        c.building = Some(super::physx_player_boat::root().join(crate::config::DEFAULT_BUILDING));
    });
    let w = sim.world_mut();
    // data/repro/rides.txt: `clear 60`
    let mut roots = w.query_filtered::<(Entity, &Transform), (With<crate::entity::Networkable>, Without<Player>, Without<crate::weapons::world_object::Parented>)>();
    let off = |t: &Transform| (t.position.x - first.p[0]).hypot(t.position.z - first.p[2]);
    let cleared: Vec<Entity> = roots.iter(w).filter(|r| off(r.1) < 60.0).map(|r| r.0).collect();
    cleared.into_iter().for_each(|r| crate::entity::kill::kill(w, r));
    // the first fixed step makes the scene
    drop(sim.step(TICK, Vec::new()));
    let standing = spawn(sim.world_mut(), &under, stood);
    drop(sim.step(TICK * 2, Vec::new()));
    let w = sim.world_mut();
    let spawned = spawn(w, &over, first);
    cars::with_car(w, standing, |px, c| {
        px.set_body_pose(c.id, [stood.p[0], stood.p[1], stood.p[2], stood.q[0], stood.q[1], stood.q[2], stood.q[3]], true);
        px.set_velocity(c.id, stood.v, stood.w);
    })
    .expect("the standing one is not in the scene");
    cars::write_back(w);
    w.non_send::<Scene>().world.contacts();
    println!();
    for (i, next) in (3u32..).zip(&over.steps[1..6]) {
        sim.step(TICK * i, Vec::new());
        let w = sim.world();
        let body = push::body(w, spawned).expect("the spawned one is not in the scene");
        let st = w.non_send::<Scene>().world.state(body.id);
        let ram = cars::state(w, standing).unwrap();
        println!("under {} ours p {:?} q {:?} v {:?} w {:?}", next.time, ram.p, ram.q, ram.v, ram.w);
        if let Some(s) = under.steps.iter().find(|s| s.time == next.time) {
            println!("under {} vanilla p {:?} q {:?} v {:?} w {:?}", next.time, s.p, s.q, s.v, s.w);
        }
        print_contacts(w, body.id, next.time - 0.0625);
        println!("state {} ours p {:?} v {:?} w {:?}", next.time, st.p, st.v, st.w);
        println!("state {} vanilla p {:?} v {:?} w {:?}", next.time, next.p, next.v, next.w);
    }
}
